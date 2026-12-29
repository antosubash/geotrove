//! Raster tiles from cloud-optimised GeoTIFFs on the web map grid.

mod cog;
mod render;
mod values;
mod window;

use async_tiff::error::AsyncTiffError;

pub use cog::{Cog, Level, Shading};
pub use render::{Class, Ramp, Style, render};
pub(crate) use render::{colours, encode};
pub use values::values_at;
use window::picture_bounds;
pub(crate) use window::picture_square;
pub use window::{PixelWindow, Window, preview_window, read_window, tile_window};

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
    draw(cog, index, window, style).await
}

/// A raster in one small picture.
pub struct Preview {
    /// 256 by 256 pixels in web mercator.
    pub png: Vec<u8>,
    /// What the square picture covers, with the room around the raster: west, south, east and north in degrees.
    pub bounds: [f64; 4],
}

/// Draws all of `bounds`, or nothing if the raster has no data there. The bounds are west, south, east and north in
/// degrees.
pub async fn preview(cog: &Cog, bounds: [f64; 4], style: &Style) -> Result<Option<Preview>, RasterError> {
    let Some((index, window)) = preview_window(bounds, cog.levels()) else {
        return Ok(None);
    };
    let bounds = picture_bounds(&cog.levels()[index], &window);

    Ok(draw(cog, index, window, style)
        .await?
        .map(|png| Preview { png, bounds }))
}

async fn draw(cog: &Cog, level: usize, window: PixelWindow, style: &Style) -> Result<Option<Vec<u8>>, RasterError> {
    let window = read_window(cog, level, window).await?;
    if window.is_empty() {
        return Ok(None);
    }
    let style = style.clone();
    Ok(Some(
        tokio::task::spawn_blocking(move || render(&window, &style)).await?,
    ))
}
