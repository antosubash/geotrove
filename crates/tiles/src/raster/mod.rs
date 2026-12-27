//! Raster tiles from cloud-optimised GeoTIFFs on the web map grid.

mod cog;
mod render;
mod window;

use async_tiff::error::AsyncTiffError;

pub use cog::{Cog, Level, Shading};
pub use render::{Class, Ramp, Style, render};
pub use window::{PixelWindow, Window, read_window, tile_window};

#[derive(Debug, thiserror::Error)]
pub enum RasterError {
    #[error("cannot read the raster: {0}")]
    Read(#[from] AsyncTiffError),
    #[error("not a map-ready raster: {0}")]
    Unsupported(&'static str),
    #[error("drawing stopped: {0}")]
    Stopped(#[from] tokio::task::JoinError),
}

/// Draws one map tile as a PNG, or nothing if the raster has no data there.
pub async fn tile(cog: &Cog, z: u8, x: u32, y: u32, style: &Style) -> Result<Option<Vec<u8>>, RasterError> {
    let index = cog.level_for(z);
    let Some(window) = tile_window(z, x, y, &cog.levels()[index]) else {
        return Ok(None);
    };
    let window = read_window(cog, index, window).await?;
    if window.is_empty() {
        return Ok(None);
    }
    let style = style.clone();
    Ok(Some(
        tokio::task::spawn_blocking(move || render(&window, &style)).await?,
    ))
}
