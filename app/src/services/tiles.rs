//! Draws tiles of map-ready copies. It does not check access: ask only after the policy has allowed it.

use std::sync::Arc;
use std::thread::available_parallelism;
use std::time::Duration;

use geotrove_tiles::{Archive, Cog, Ground, LayerPaint, Preview, RasterError, Shading, Style, vector_tile};
use laravel::axum::body::Bytes;
use laravel::container::{Inject, singleton};
use laravel::str::Uuid;
use moka::future::Cache;
use moka::policy::EvictionPolicy;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use tokio::sync::Semaphore;

use crate::models::meta::{MapAt, RasterMeta};
use crate::models::{DatasetVersion, Meta};
use crate::services::derived_files::DerivedFiles;
use crate::services::large_files::LargeFiles;

/// A raster's header lists every block of its file, so the cache is bounded by their weight, not their number.
const RASTER_CACHE_BYTES: u64 = 256 * 1024 * 1024;

/// An open archive holds little more than its first directory, at most 16 KiB of it as stored.
const OPEN_ARCHIVES: u64 = 256;

/// Far longer than a range of a header or a block takes from a storage that works.
const READ_LIMIT: Duration = Duration::from_secs(20);

/// What a raster's file lets a style change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colouring {
    /// The values that the colours run between.
    pub range: bool,
    pub ramp: bool,
    pub classes: bool,
}

/// A place on the map, in degrees.
#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// From -180 to 180, positive to the east of Greenwich.
    pub longitude: f64,
    /// From -90 to 90, positive to the north of the equator.
    pub latitude: f64,
}

/// The file of one map of a raster version.
#[derive(Clone, Debug)]
pub struct MapFile {
    id: (Uuid, MapAt),
    key: String,
}

impl MapFile {
    /// `None` if the version has no such map.
    pub fn of(version: &DatasetVersion, meta: &RasterMeta, at: MapAt) -> Option<Self> {
        let name = meta.map_name(at)?;

        Some(Self {
            id: (version.id, at),
            key: version.map_key(&name),
        })
    }

    /// The map that is shown where nobody names one.
    pub fn first(version: &DatasetVersion) -> laravel::Result<Self> {
        let Meta::Raster(meta) = Meta::of(version)? else {
            return Err(laravel::Error::msg("only a raster has maps of this kind"));
        };

        Self::of(version, &meta, MapAt::default()).ok_or_else(|| laravel::Error::msg("a raster has no first map"))
    }
}

pub struct Tiles {
    /// Versions never change once ready, so an opened file stays right.
    rasters: Cache<(Uuid, MapAt), Arc<Cog>>,
    archives: Cache<Uuid, Arc<Archive>>,
    /// Keeps drawing from taking the processor away from pages and sign-ins.
    drawing: Arc<Semaphore>,
}

#[singleton]
async fn tiles() -> laravel::Result<Tiles> {
    Ok(Tiles::new(RASTER_CACHE_BYTES))
}

impl Tiles {
    /// Keeps up to `raster_cache_bytes` of opened rasters.
    pub fn new(raster_cache_bytes: u64) -> Self {
        Self {
            rasters: Cache::builder()
                .max_capacity(raster_cache_bytes)
                .weigher(|_, cog: &Arc<Cog>| u32::try_from(cog.memory_bytes()).unwrap_or(u32::MAX))
                // The default keeps out a newcomer that would push out many others, however often
                // it is asked for. A large raster would then be opened again for every tile.
                .eviction_policy(EvictionPolicy::lru())
                .build(),
            archives: Cache::builder()
                .max_capacity(OPEN_ARCHIVES)
                .eviction_policy(EvictionPolicy::lru())
                .build(),
            drawing: Arc::new(Semaphore::new(available_parallelism().map_or(1, |cores| cores.get()))),
        }
    }

    /// Whether the header of this version's first map is in the cache. The tests ask this.
    pub async fn holds(&self, version: Uuid) -> bool {
        self.rasters.run_pending_tasks().await;
        self.rasters.contains_key(&(version, MapAt::default()))
    }

    /// How much memory the opened rasters take, and how many they are. The tests ask this.
    pub async fn held(&self) -> (u64, u64) {
        self.rasters.run_pending_tasks().await;
        (self.rasters.weighted_size(), self.rasters.entry_count())
    }

    /// The stored bytes of a vector tile and how they are compressed, or `None` where the archive
    /// has no tile.
    pub async fn vector(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        (z, x, y): (u8, u32, u32),
    ) -> laravel::Result<Option<(Bytes, Option<&'static str>)>> {
        // Nothing is drawn and opening reads little, so this takes no permit and no task of its own.
        let archive = self.archive(files, version).await?;
        let tile = vector_tile(&archive, z, x, y)
            .await
            .map_err(|error| failure(version.id, &error))?;

        Ok(tile.map(|tile| (tile, archive.content_encoding())))
    }

    async fn archive(&self, files: Inject<LargeFiles>, version: &DatasetVersion) -> laravel::Result<Arc<Archive>> {
        let (id, key) = (version.id, version.derived_key());

        self.archives
            .try_get_with(id, async move {
                let store = Arc::new(DerivedFiles::new(files, READ_LIMIT));
                Archive::open(store, key.into()).await.map(Arc::new)
            })
            .await
            .map_err(|error| failure(id, error.as_ref()))
    }

    /// What of a style changes how this raster looks.
    pub async fn colouring(&self, files: Inject<LargeFiles>, map: &MapFile) -> laravel::Result<Colouring> {
        let cog = open_raster(self.rasters.clone(), files, map.clone()).await?;
        let shading = cog.shading();

        Ok(Colouring {
            range: matches!(shading, Shading::Ramp | Shading::Range),
            ramp: shading == Shading::Ramp,
            classes: cog.takes_classes(),
        })
    }

    /// A PNG, or `None` where the raster has no data.
    pub async fn raster(
        &self,
        files: Inject<LargeFiles>,
        map: &MapFile,
        (z, x, y): (u8, u32, u32),
        style: Style,
    ) -> laravel::Result<Option<Vec<u8>>> {
        self.draw(files, map, move |cog| async move {
            geotrove_tiles::tile(&cog, z, x, y, &style).await
        })
        .await
    }

    /// One small picture of all of `bounds`: west, south, east and north.
    pub async fn preview(
        &self,
        files: Inject<LargeFiles>,
        map: &MapFile,
        bounds: [f64; 4],
        style: Style,
    ) -> laravel::Result<Option<Preview>> {
        self.draw(files, map, move |cog| async move {
            geotrove_tiles::preview(&cog, bounds, &style).await
        })
        .await
    }

    /// `preview` on a map of the countries.
    pub async fn raster_picture(
        &self,
        files: Inject<LargeFiles>,
        map: &MapFile,
        bounds: [f64; 4],
        style: Style,
        ground: &'static Ground,
    ) -> laravel::Result<Option<Vec<u8>>> {
        self.draw(files, map, move |cog| async move {
            geotrove_tiles::raster_picture(&cog, bounds, &style, ground).await
        })
        .await
    }

    /// The same for a vector file.
    pub async fn vector_picture(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        bounds: [f64; 4],
        layers: Vec<LayerPaint>,
        ground: &'static Ground,
    ) -> laravel::Result<Option<Vec<u8>>> {
        let permit = Arc::clone(&self.drawing).acquire_owned().await?;
        let archive = self.archive(files, version).await?;
        let id = version.id;

        // The permit stays with the work, as in `draw`.
        let drawn = tokio::spawn(async move {
            let _permit = permit;

            geotrove_tiles::vector_picture(&archive, bounds, layers, ground)
                .await
                .map_err(|error| failure(id, &error))
        });

        drawn.await?
    }

    /// The value of each band at a place, or `None` outside the raster. The map-ready copy of a raster with more than
    /// four bands has only those that the map draws.
    pub async fn values(
        &self,
        files: Inject<LargeFiles>,
        map: &MapFile,
        Place { longitude, latitude }: Place,
    ) -> laravel::Result<Option<Vec<Option<f64>>>> {
        self.draw(files, map, move |cog| async move {
            geotrove_tiles::values_at(&cog, longitude, latitude).await
        })
        .await
    }

    async fn draw<F, T>(
        &self,
        files: Inject<LargeFiles>,
        map: &MapFile,
        picture: impl FnOnce(Arc<Cog>) -> F + Send + 'static,
    ) -> laravel::Result<Option<T>>
    where
        F: Future<Output = Result<Option<T>, RasterError>> + Send,
        T: Send + 'static,
    {
        let permit = Arc::clone(&self.drawing).acquire_owned().await?;
        let (rasters, map) = (self.rasters.clone(), map.clone());

        // Goes on if the browser gives up, so that a header that takes long is opened once and not
        // started again by every tile. The permit goes with it, until the work has really ended.
        let drawn = tokio::spawn(async move {
            let _permit = permit;
            let id = map.id.0;
            let cog = open_raster(rasters, files, map).await?;

            picture(cog).await.map_err(|error| failure(id, &error))
        });

        drawn.await?
    }
}

/// Opens a map once, however many ask for it, and does not keep a failure. It runs in a task of its own,
/// so that a header that takes long is not started again when a browser gives up.
async fn open_raster(
    rasters: Cache<(Uuid, MapAt), Arc<Cog>>,
    files: Inject<LargeFiles>,
    MapFile { id, key }: MapFile,
) -> laravel::Result<Arc<Cog>> {
    let opening = tokio::spawn(async move {
        rasters
            .try_get_with(id, async move {
                let store = Arc::new(DerivedFiles::new(files, READ_LIMIT));
                Cog::open(store, key.into()).await.map(Arc::new)
            })
            .await
            .map_err(|error| failure(id.0, error.as_ref()))
    });

    opening.await?
}

/// An error for the log, with the version and every cause, such as what the storage said.
fn failure(version: Uuid, error: &dyn std::error::Error) -> laravel::Error {
    let mut message = format!("tiles of version {version}: {error}");
    let mut cause = error.source();
    while let Some(error) = cause {
        message = format!("{message}: {error}");
        cause = error.source();
    }

    laravel::Error::msg(message)
}
