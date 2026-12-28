//! Opens a map-ready raster and reads where its overview levels lie on the web map grid.

use std::sync::Arc;

use async_tiff::metadata::TiffMetadataReader;
use async_tiff::metadata::cache::ReadaheadMetadataCache;
use async_tiff::reader::ObjectReader;
use async_tiff::tags::{ExtraSamples, PhotometricInterpretation, SampleFormat};
use async_tiff::{ImageFileDirectory, TIFF};
use object_store::ObjectStore;
use object_store::path::Path;
use tokio::task::JoinSet;

use super::RasterError;
use crate::grid::{HALF_WORLD, MAX_ZOOM, TILE};

/// The largest block, once decoded, that is worth holding in memory.
const MAX_BLOCK_BYTES: u64 = 64 << 20;

/// What of a [`Style`](super::Style) changes how a raster looks. Classes are not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shading {
    /// A single band: `min`, `max` and `ramp`.
    Ramp,
    /// Colours with more than 8 bits: `min` and `max`.
    Range,
    /// A colour table, or 8-bit colours: nothing.
    Fixed,
}

/// One overview level, placed in the pixels of its zoom level on the web map grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    pub zoom: u8,
    pub width: u32,
    pub height: u32,
    /// World pixels between the left edge of the map and the left edge of the raster.
    pub left: f64,
    /// World pixels between the top edge of the map and the top edge of the raster.
    pub top: f64,
}

/// An opened raster. It holds the header only, but that lists every block of the file,
/// so a cache of opened rasters must be bounded by [`Cog::memory_bytes`], not by their number.
#[derive(Debug)]
pub struct Cog {
    pub(super) reader: ObjectReader,
    tiff: TIFF,
    /// Which image in the file each level is.
    images: Vec<usize>,
    levels: Vec<Level>,
    /// The bands that are drawn: red, green and blue, or a single one.
    pub(super) bands: Vec<usize>,
    pub(super) alpha_band: Option<usize>,
    nodata: Option<f64>,
    pub(super) palette: Option<Arc<[u16]>>,
}

impl Cog {
    /// Reads the header of a raster that the converter made.
    pub async fn open(store: Arc<dyn ObjectStore>, path: Path) -> Result<Self, RasterError> {
        let reader = ObjectReader::new(store, path);
        let tiff = read_header(reader.clone()).await?;

        // Bit 4 of the subfile type marks a mask, which is not a level of its own.
        let images: Vec<usize> = (0..tiff.ifds().len())
            .filter(|&i| tiff.ifds()[i].new_subfile_type().is_none_or(|kind| kind & 4 == 0))
            .collect();
        let first = images.first().map(|&i| &tiff.ifds()[i]);
        let first = first.ok_or(RasterError::Unsupported("the file has no image"))?;
        check_pixels(first)?;
        let levels = levels(&tiff, &images)?;

        let samples = usize::from(first.samples_per_pixel());
        let extra = first.extra_samples().unwrap_or_default();
        let alpha_band = extra
            .iter()
            .position(|e| matches!(*e, ExtraSamples::AssociatedAlpha | ExtraSamples::UnassociatedAlpha))
            .and_then(|at| (samples + at).checked_sub(extra.len()));
        let rgb = first.photometric_interpretation() == PhotometricInterpretation::RGB && samples >= 3;
        let bands = if rgb { vec![0, 1, 2] } else { vec![0] };
        let palette = first
            .colormap()
            .filter(|_| first.photometric_interpretation() == PhotometricInterpretation::RGBPalette)
            .cloned();
        let nodata = first.gdal_nodata().and_then(|value| value.trim().parse().ok());

        Ok(Self {
            reader,
            images,
            levels,
            bands,
            alpha_band,
            nodata,
            palette,
            tiff,
        })
    }

    pub fn shading(&self) -> Shading {
        let eight_bit = self.tiff.ifds().get(self.images[0]).is_some_and(|image| {
            image.bits_per_sample().first() == Some(&8)
                && matches!(image.sample_format().first(), Some(SampleFormat::Uint) | None)
        });
        match (self.bands.len(), &self.palette) {
            (1, None) => Shading::Ramp,
            (1, Some(_)) => Shading::Fixed,
            _ if eight_bit => Shading::Fixed,
            _ => Shading::Range,
        }
    }

    /// Whether a style can give classes their own colours: only a single band has values to name.
    pub fn takes_classes(&self) -> bool {
        self.bands.len() == 1
    }

    /// The value of pixels without data, as the pixels hold it. GDAL writes it as text, and a 32-bit raster holds it
    /// rounded.
    pub(super) fn nodata(&self, single: bool) -> Option<f64> {
        self.nodata
            .map(|value| if single { f64::from(value as f32) } else { value })
    }

    /// Roughly what keeping this raster open costs.
    pub fn memory_bytes(&self) -> u64 {
        let images = self.tiff.ifds();
        let listed: usize = images
            .iter()
            .map(|image| {
                image.tile_offsets().map_or(0, <[u64]>::len) + image.tile_byte_counts().map_or(0, <[u64]>::len)
            })
            .sum();
        // All tags and their text sit before the first block, so that position bounds them.
        let header = images
            .iter()
            .flat_map(|image| image.tile_offsets().unwrap_or_default())
            .copied()
            .filter(|&offset| offset > 0)
            .min()
            .unwrap_or(0);
        (listed * size_of::<u64>() + size_of_val(images)) as u64 + 2 * header
    }

    /// The overview levels, full resolution first.
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// The level with the zoom of the map, or else the nearest one.
    pub fn level_for(&self, zoom: u8) -> usize {
        let distance = |level: &Level| level.zoom.abs_diff(zoom);
        (0..self.levels.len())
            .min_by_key(|&i| distance(&self.levels[i]))
            .unwrap_or(0)
    }

    pub(super) fn image(&self, level: usize) -> Result<&ImageFileDirectory, RasterError> {
        let image = self.images.get(level).and_then(|&i| self.tiff.ifds().get(i));
        image.ok_or(RasterError::Unsupported("there is no such level"))
    }
}

/// The TIFF reader panics on some headers, so it runs in a task of its own to turn that into an error.
/// The task stops if the caller stops waiting.
async fn read_header(reader: ObjectReader) -> Result<TIFF, RasterError> {
    let mut task = JoinSet::new();
    task.spawn(async move {
        let cache = ReadaheadMetadataCache::new(reader);
        let mut metadata = TiffMetadataReader::try_open(&cache).await?;
        metadata.read(&cache).await
    });
    match task.join_next().await {
        Some(Ok(tiff)) => Ok(tiff?),
        Some(Err(error)) if !error.is_panic() => Err(error.into()),
        _ => Err(RasterError::Unsupported("its header cannot be read")),
    }
}

fn check_pixels(image: &ImageFileDirectory) -> Result<(), RasterError> {
    let bits = image.bits_per_sample().first().copied().unwrap_or(0);
    let supported = match image.sample_format().first() {
        Some(SampleFormat::Uint) | Some(SampleFormat::Int) | None => matches!(bits, 8 | 16 | 32),
        Some(SampleFormat::Float) => matches!(bits, 32 | 64),
        _ => false,
    };
    if !supported || image.bits_per_sample().iter().any(|&b| b != bits) {
        return Err(RasterError::Unsupported("the pixel type is not supported"));
    }
    Ok(())
}

fn levels(tiff: &TIFF, images: &[usize]) -> Result<Vec<Level>, RasterError> {
    let off_grid = RasterError::Unsupported("it is not on the web map grid");
    let first = &tiff.ifds()[images[0]];
    let (Some([sx, sy, ..]), Some([i, j, _, x, y, ..])) = (first.model_pixel_scale(), first.model_tiepoint()) else {
        return Err(off_grid);
    };
    let zoom = (2.0 * HALF_WORLD / TILE as f64 / sx).log2();
    let on_grid = (zoom - zoom.round()).abs() < 1e-6 && (sx - sy).abs() < sx * 1e-6;
    if !on_grid || !(0.0..=f64::from(MAX_ZOOM)).contains(&zoom.round()) {
        return Err(off_grid);
    }
    let zoom = zoom.round() as u8;
    // Where the file says its values are points (2), the tie point is the centre of a pixel.
    let centred = first.geo_key_directory().and_then(|keys| keys.raster_type) == Some(2);
    let half = if centred { 0.5 } else { 0.0 };
    let (i, j) = (i + half, j + half);
    // Whole pixels on a level aligned to the grid, but for the rounding of metres.
    let snap = |pixels: f64| {
        if (pixels - pixels.round()).abs() < 1e-3 {
            pixels.round()
        } else {
            pixels
        }
    };
    let left = snap((x - i * sx + HALF_WORLD) / sx);
    let top = snap((HALF_WORLD - (y + j * sy)) / sy);

    images
        .iter()
        .enumerate()
        .map(|(halvings, &index)| {
            let image = &tiff.ifds()[index];
            check_blocks(image)?;
            // Overviews carry no position of their own; each halves the one before.
            let longest = |image: &ImageFileDirectory| f64::from(image.image_width().max(image.image_height()));
            let halved = longest(first) / 2f64.powi(halvings as i32);
            if halvings > usize::from(zoom) || (longest(image) - halved).abs() >= 1.0 {
                return Err(RasterError::Unsupported(
                    "its overviews do not each halve the one before",
                ));
            }
            let shrink = f64::from(1u32 << halvings);
            Ok(Level {
                zoom: zoom - halvings as u8,
                width: image.image_width(),
                height: image.image_height(),
                left: left / shrink,
                top: top / shrink,
            })
        })
        .collect()
}

fn check_blocks(image: &ImageFileDirectory) -> Result<(), RasterError> {
    let (Some(width), Some(height)) = (image.tile_width(), image.tile_height()) else {
        return Err(RasterError::Unsupported("it is not stored in blocks"));
    };
    let bytes = [
        u64::from(width),
        u64::from(height),
        u64::from(image.samples_per_pixel()),
        u64::from(image.bits_per_sample().first().copied().unwrap_or(0).div_ceil(8)),
    ]
    .into_iter()
    .try_fold(1u64, u64::checked_mul);
    match bytes {
        Some(bytes) if (1..=MAX_BLOCK_BYTES).contains(&bytes) => Ok(()),
        _ => Err(RasterError::Unsupported("its blocks are too large")),
    }
}
