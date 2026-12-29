//! Vector tiles from PMTiles archives. Tiles are passed on as they are stored.

use std::ops::RangeInclusive;
use std::sync::Arc;

use bytes::Bytes;
use object_store::ObjectStore;
use object_store::path::Path;
use pmtiles::{AsyncPmTilesReader, ObjectStoreBackend, PmtError, TileCoord, TileType};

use crate::grid::tile_exists;

#[derive(Debug, thiserror::Error)]
pub enum VectorError {
    #[error("cannot read the archive: {0}")]
    Read(#[from] PmtError),
    #[error("the archive does not hold vector tiles")]
    NotVector,
    #[error("cannot read a tile: {0}")]
    Tile(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("drawing stopped: {0}")]
    Stopped(#[from] tokio::task::JoinError),
}

/// An opened archive. It holds the header and the first directory only, so it is cheap to keep.
pub struct Archive {
    reader: AsyncPmTilesReader<ObjectStoreBackend>,
}

impl Archive {
    /// Reads the start of an archive that the converter made.
    pub async fn open(store: Arc<dyn ObjectStore>, path: Path) -> Result<Self, VectorError> {
        let backend = ObjectStoreBackend::new(Box::new(store), path);
        let reader = AsyncPmTilesReader::try_from_source(backend).await?;
        if reader.get_header().tile_type != TileType::Mvt {
            return Err(VectorError::NotVector);
        }
        Ok(Self { reader })
    }

    /// How the tiles are compressed, as a `Content-Encoding` header says it.
    pub fn content_encoding(&self) -> Option<&'static str> {
        self.reader.get_header().tile_compression.content_encoding()
    }

    /// The zoom levels that it has tiles for.
    pub(crate) fn zooms(&self) -> RangeInclusive<u8> {
        let header = self.reader.get_header();
        // A damaged header may have them the wrong way round.
        header.min_zoom.min(header.max_zoom)..=header.max_zoom
    }

    /// A tile without its compression.
    pub(crate) async fn unpacked(&self, tile: TileCoord) -> Result<Option<Bytes>, VectorError> {
        Ok(self.reader.get_tile_decompressed(tile).await?)
    }
}

/// The stored bytes of one map tile, or nothing if the archive has none there.
pub async fn vector_tile(archive: &Archive, z: u8, x: u32, y: u32) -> Result<Option<Bytes>, VectorError> {
    if !tile_exists(z, x, y) {
        return Ok(None);
    }
    let coord = TileCoord::new(z, x, y)?;
    Ok(archive.reader.get_tile(coord).await?)
}
