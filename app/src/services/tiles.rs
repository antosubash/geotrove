//! Draws tiles of map-ready copies. It does not check access: ask only after the policy has allowed it.

use std::sync::Arc;
use std::thread::available_parallelism;

use geotrove_tiles::{Cog, Style};
use laravel::container::{Inject, singleton};
use laravel::str::Uuid;
use moka::future::Cache;
use tokio::sync::Semaphore;

use crate::models::DatasetVersion;
use crate::services::derived_files::DerivedFiles;
use crate::services::large_files::LargeFiles;

/// A raster's header lists every block of its file, so the cache is bounded by their weight, not their number.
const RASTER_CACHE_BYTES: u64 = 256 * 1024 * 1024;

pub struct Tiles {
    /// Versions never change once ready, so an opened file stays right.
    rasters: Cache<Uuid, Arc<Cog>>,
    /// Keeps drawing from taking the processor away from pages and sign-ins.
    drawing: Arc<Semaphore>,
}

#[singleton]
async fn tiles() -> laravel::Result<Tiles> {
    Ok(Tiles {
        rasters: Cache::builder()
            .max_capacity(RASTER_CACHE_BYTES)
            .weigher(|_, cog: &Arc<Cog>| u32::try_from(cog.memory_bytes()).unwrap_or(u32::MAX))
            .build(),
        drawing: Arc::new(Semaphore::new(available_parallelism().map_or(1, |cores| cores.get()))),
    })
}

impl Tiles {
    /// A PNG, or `None` where the raster has no data.
    pub async fn raster(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        (z, x, y): (u8, u32, u32),
        style: Style,
    ) -> laravel::Result<Option<Vec<u8>>> {
        let permit = Arc::clone(&self.drawing).acquire_owned().await?;
        let key = version.derived_key();
        // Opens a version once, however many tiles ask for it, and does not keep a failure.
        let cog = self
            .rasters
            .try_get_with(version.id, async move {
                let store = Arc::new(DerivedFiles(files));
                Cog::open(store, key.into()).await.map(Arc::new)
            })
            .await
            .map_err(|error| laravel::Error::msg(error.to_string()))?;

        // The drawing goes on in a thread if the browser gives up, so the permit goes with it.
        let tile = tokio::spawn(async move {
            let _permit = permit;
            geotrove_tiles::tile(&cog, z, x, y, &style).await
        });

        Ok(tile.await??)
    }
}
