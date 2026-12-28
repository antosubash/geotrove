//! The values of a raster at one place.

use async_tiff::TypedArray;
use async_tiff::decoder::DecoderRegistry;
use async_tiff::tags::PlanarConfiguration;

use super::window::{Pixels, is_stored};
use super::{Cog, RasterError};
use crate::grid::{TILE, on_the_map, world_position};

/// The value of each band in the pixel that holds this place, without the one that only says where data is. A band
/// without data there has none. Nothing if the place is outside the raster.
pub async fn values_at(cog: &Cog, longitude: f64, latitude: f64) -> Result<Option<Vec<Option<f64>>>, RasterError> {
    let (image, level) = (cog.image(0)?, &cog.levels()[0]);
    if !on_the_map(longitude, latitude) {
        return Ok(None);
    }
    let (across, down) = world_position(longitude, latitude);
    let world = TILE as f64 * 2f64.powi(i32::from(level.zoom));
    let inside = |place: f64, size: u32| (0.0..f64::from(size)).contains(&place).then_some(place as usize);
    let (Some(column), Some(row)) = (
        inside(across * world - level.left, level.width),
        inside(down * world - level.top, level.height),
    ) else {
        return Ok(None);
    };
    let (Some(width), Some(height)) = (image.tile_width(), image.tile_height()) else {
        return Err(RasterError::Unsupported("it is not stored in blocks"));
    };
    let (width, height) = (width as usize, height as usize);

    let alpha = cog.alpha_band;
    let place = (column / width, row / height);
    if !is_stored(image, place) {
        let bands = usize::from(image.samples_per_pixel()) - usize::from(alpha.is_some());
        return Ok(Some(vec![None; bands]));
    }
    let block = image.fetch_tile(place.0, place.1, &cog.reader).await?;
    let planar = image.planar_configuration() == PlanarConfiguration::Planar;
    let drawn = cog.bands.clone();
    let nodata = [false, true].map(|single| cog.nodata(single));

    tokio::task::spawn_blocking(move || {
        let array = block.decode(&DecoderRegistry::default())?;
        let pixels = Pixels::new(&array, planar)?;
        let single = matches!(array.data(), TypedArray::Float32(_));
        let nodata = nodata[usize::from(single)];
        let at = |band| pixels.get(band, (column % width, row % height));
        let covered = match alpha {
            Some(band) => at(band)? != 0.0,
            None => true,
        };

        let is_nodata = |value: f64| value.is_nan() || nodata == Some(value);
        let mut blank = true;
        for &band in &drawn {
            blank &= is_nodata(at(band)?);
        }
        // The three bands of a colour belong together, as on the map: a colour may well have no red at all.
        let colour = drawn.len() == 3 && !blank;

        (0..pixels.bands)
            .filter(|&band| Some(band) != alpha)
            .map(|band| {
                let value = at(band)?;
                let part_of_colour = colour && drawn.contains(&band) && !value.is_nan();
                let is_data = covered && (part_of_colour || !is_nodata(value));
                Ok(is_data.then(|| if single { shortest(value) } else { value }))
            })
            .collect::<Result<_, _>>()
            .map(Some)
    })
    .await?
}

/// 0.1 in 32 bits would otherwise read 0.10000000149011612.
fn shortest(value: f64) -> f64 {
    (value as f32).to_string().parse().unwrap_or(value)
}
