//! Reads the part of a level that one map tile covers.

use std::sync::Arc;

use async_tiff::decoder::DecoderRegistry;
use async_tiff::tags::PlanarConfiguration;
use async_tiff::{Array, ImageFileDirectory, Tile, TileByteRange, TypedArray};

use super::{Class, Cog, Level, RasterError, Shading};
use crate::grid::{TILE, degrees, tile_exists, world_position};

/// A tile can touch four blocks, or a few more below the smallest overview. A file that would need
/// more has no overviews worth the name, and reading it would cost too much.
const MAX_BLOCKS: usize = 16;

/// Where a map tile lies on a level, in that level's pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelWindow {
    /// Left edge of the tile.
    pub x0: f64,
    /// Top edge of the tile.
    pub y0: f64,
    /// Level pixels per tile pixel: 1 when the zooms match.
    pub scale: f64,
}

/// The pixels of one map tile, 256 by 256, taken from a level without blending.
#[derive(Debug)]
pub struct Window {
    channels: usize,
    values: Vec<f64>,
    alpha: Vec<u8>,
    pub(super) palette: Option<Arc<[u16]>>,
    /// Three 8-bit bands, which are colours as they are.
    pub(super) colours: bool,
    /// The raster holds 32-bit decimals.
    single: bool,
}

impl Window {
    /// Values per pixel: 3 for a colour image, otherwise 1.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Row after row, with the channels of a pixel next to each other.
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// One per pixel. 0 where there is no data.
    pub fn alpha(&self) -> &[u8] {
        &self.alpha
    }

    /// The class of a value. A 32-bit raster holds a class value such as 0.1 rounded.
    pub(super) fn class_of<'a>(&self, value: f64, classes: &'a [Class]) -> Option<&'a Class> {
        classes.iter().find(|class| self.holds(value, class.value))
    }

    /// Whether a value of the file is the one that is named, as far as its pixel type can tell.
    pub(super) fn holds(&self, value: f64, named: f64) -> bool {
        value == if self.single { f64::from(named as f32) } else { named }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.alpha.iter().all(|&a| a == 0)
    }
}

/// The place of tile `z/x/y` on a level, or nothing if the two do not overlap.
pub fn tile_window(z: u8, x: u32, y: u32, level: &Level) -> Option<PixelWindow> {
    if !tile_exists(z, x, y) {
        return None;
    }
    let scale = 2f64.powi(i32::from(level.zoom) - i32::from(z));
    let span = TILE as f64 * scale;
    let window = PixelWindow {
        x0: f64::from(x) * span - level.left,
        y0: f64::from(y) * span - level.top,
        scale,
    };
    let overlaps = |start: f64, size: u32| start < f64::from(size) && start + span > 0.0;
    (overlaps(window.x0, level.width) && overlaps(window.y0, level.height)).then_some(window)
}

/// The level, and the place on it, of a picture that holds all of `bounds`: west, south, east and north in degrees.
/// The picture is square, so the shorter side has room around it.
pub fn preview_window([west, south, east, north]: [f64; 4], levels: &[Level]) -> Option<(usize, PixelWindow)> {
    let finest = levels.first()?;
    let ((left, top), (right, bottom)) = (world_position(west, north), world_position(east, south));
    // A box without an area, such as that of a single pixel, still needs one pixel.
    let pixel = 1.0 / world_pixels(finest.zoom);
    let span = (right - left).max(bottom - top).max(pixel);
    if !span.is_finite() {
        return None;
    }

    // The coarsest level that still has a pixel for each one of the picture.
    let scale = |level: &Level| span * world_pixels(level.zoom) / TILE as f64;
    let index = levels.iter().rposition(|level| scale(level) >= 1.0).unwrap_or(0);
    let level = &levels[index];
    let corner = |start: f64, end: f64| ((start + end - span) / 2.0) * world_pixels(level.zoom);
    let window = PixelWindow {
        x0: corner(left, right) - level.left,
        y0: corner(top, bottom) - level.top,
        scale: scale(level),
    };

    Some((index, window))
}

/// The box that a picture from this place on a level covers: west, south, east and north in degrees.
pub(super) fn picture_bounds(level: &Level, window: &PixelWindow) -> [f64; 4] {
    let world = world_pixels(level.zoom);
    let span = TILE as f64 * window.scale;
    let (left, top) = (level.left + window.x0, level.top + window.y0);
    let (west, north) = degrees(left / world, top / world);
    let (east, south) = degrees((left + span) / world, (top + span) / world);

    [west, south, east, north]
}

/// Pixels along one side of the whole map at a zoom level.
fn world_pixels(zoom: u8) -> f64 {
    TILE as f64 * 2f64.powi(i32::from(zoom))
}

/// The level pixel that each of the 256 tile pixels along one side takes its value from.
fn sources(start: f64, scale: f64, size: u32) -> Vec<Option<u32>> {
    let size = f64::from(size);
    (0..TILE)
        .map(|i| {
            let from = start + i as f64 * scale;
            let mut centre = from + scale / 2.0;
            // A tile pixel wider than a level pixel still shows a raster that misses its centre.
            if scale > 1.0 && !(0.0..size).contains(&centre) {
                let (low, high) = (from.max(0.0), (from + scale).min(size));
                if low < high {
                    centre = (low + high) / 2.0;
                }
            }
            (0.0..size).contains(&centre).then_some(centre as u32)
        })
        .collect()
}

/// Whether the file has this block. Blocks without any data are left out.
pub(super) fn is_stored(image: &ImageFileDirectory, (x, y): (usize, usize)) -> bool {
    match image.tile_byte_range(x, y) {
        Some(TileByteRange::Chunky(range)) => !range.is_empty(),
        Some(TileByteRange::Planar(ranges)) => ranges.iter().all(|range| !range.is_empty()),
        None => false,
    }
}

/// Fetches the blocks that the window touches, all at once, and picks its pixels out of them.
pub async fn read_window(cog: &Cog, level: usize, win: PixelWindow) -> Result<Window, RasterError> {
    let image = cog.image(level)?;
    let columns = sources(win.x0, win.scale, image.image_width());
    let rows = sources(win.y0, win.scale, image.image_height());
    let (Some(block_width), Some(block_height)) = (image.tile_width(), image.tile_height()) else {
        return Err(RasterError::Unsupported("it is not stored in blocks"));
    };

    let touched = |pixels: &[Option<u32>], block: u32| {
        let mut blocks: Vec<usize> = pixels.iter().flatten().map(|&p| (p / block) as usize).collect();
        blocks.dedup();
        blocks
    };
    let (across, down) = (touched(&columns, block_width), touched(&rows, block_height));
    if across.len() * down.len() > MAX_BLOCKS {
        return Err(RasterError::Unsupported("it has no overview small enough"));
    }
    // The others stay empty here.
    let stored: Vec<(usize, usize)> = down
        .iter()
        .flat_map(|&y| across.iter().map(move |&x| (x, y)))
        .filter(|&place| is_stored(image, place))
        .collect();
    let blocks = image.fetch_tiles(&stored, &cog.reader).await?;

    let sampler = Sampler {
        columns,
        rows,
        block: (block_width, block_height),
        planar: image.planar_configuration() == PlanarConfiguration::Planar,
        bands: cog.bands.clone(),
        alpha_band: cog.alpha_band,
        nodata: [false, true].map(|single| cog.nodata(single)),
        palette: cog.palette.clone(),
        // The one rule for what is drawn as it is, which pages also ask to offer their controls.
        colours: cog.bands.len() == 3 && cog.shading() == Shading::Fixed,
    };
    tokio::task::spawn_blocking(move || sampler.sample(blocks)).await?
}

/// Everything decoding needs, owned, so it can run away from the request threads.
struct Sampler {
    columns: Vec<Option<u32>>,
    rows: Vec<Option<u32>>,
    block: (u32, u32),
    planar: bool,
    bands: Vec<usize>,
    alpha_band: Option<usize>,
    /// For most rasters, and for one of 32-bit decimals.
    nodata: [Option<f64>; 2],
    palette: Option<Arc<[u16]>>,
    colours: bool,
}

impl Sampler {
    fn sample(self, blocks: Vec<Tile>) -> Result<Window, RasterError> {
        let decoders = DecoderRegistry::default();
        let channels = self.bands.len();
        let mut values = vec![0.0; TILE * TILE * channels];
        let mut alpha = vec![0u8; TILE * TILE];
        let mut single = false;

        for block in blocks {
            let at = (block.x() as u32, block.y() as u32);
            let array = block.decode(&decoders)?;
            let pixels = Pixels::new(&array, self.planar)?;
            let eight_bit = matches!(array.data(), TypedArray::UInt8(_));
            single = matches!(array.data(), TypedArray::Float32(_));
            let needed = self.bands.iter().chain(self.alpha_band.iter()).max();
            if needed.is_none_or(|&band| band >= pixels.bands) {
                return Err(RasterError::Unsupported("a block has too few bands"));
            }
            let nodata = self.nodata[usize::from(single)];

            for (row, source_row) in self.rows.iter().enumerate() {
                let Some(source_row) = source_row.filter(|r| r / self.block.1 == at.1) else {
                    continue;
                };
                for (col, source_col) in self.columns.iter().enumerate() {
                    let Some(source_col) = source_col.filter(|c| c / self.block.0 == at.0) else {
                        continue;
                    };
                    let inside = (
                        (source_col % self.block.0) as usize,
                        (source_row % self.block.1) as usize,
                    );
                    let index = row * TILE + col;
                    let out = &mut values[index * channels..(index + 1) * channels];
                    for (value, &band) in out.iter_mut().zip(&self.bands) {
                        *value = pixels.get(band, inside)?;
                    }
                    let not_a_number = out.iter().any(|v| v.is_nan());
                    let empty = nodata.is_some_and(|nodata| out.iter().all(|&v| v == nodata));
                    alpha[index] = match self.alpha_band {
                        _ if not_a_number || empty => 0,
                        None => 255,
                        Some(band) => match pixels.get(band, inside)? {
                            a if eight_bit => a as u8,
                            0.0 => 0,
                            _ => 255,
                        },
                    };
                }
            }
        }

        Ok(Window {
            channels,
            values,
            alpha,
            colours: self.colours,
            single,
            palette: self.palette,
        })
    }
}

/// A decoded block, whichever way its bands are laid out.
pub(super) struct Pixels<'a> {
    data: &'a TypedArray,
    width: usize,
    height: usize,
    pub(super) bands: usize,
    planar: bool,
}

impl<'a> Pixels<'a> {
    pub(super) fn new(array: &'a Array, planar: bool) -> Result<Self, RasterError> {
        let [a, b, c] = array.shape();
        let (bands, height, width) = if planar { (a, b, c) } else { (c, a, b) };
        Ok(Self {
            data: array.data(),
            width,
            height,
            bands,
            planar,
        })
    }

    pub(super) fn get(&self, band: usize, (x, y): (usize, usize)) -> Result<f64, RasterError> {
        let short = RasterError::Unsupported("a block is too small");
        if x >= self.width || y >= self.height {
            return Err(short);
        }
        let index = if self.planar {
            (band * self.height + y) * self.width + x
        } else {
            (y * self.width + x) * self.bands + band
        };
        let value = match self.data {
            TypedArray::UInt8(d) => d.get(index).map(|&v| f64::from(v)),
            TypedArray::UInt16(d) => d.get(index).map(|&v| f64::from(v)),
            TypedArray::UInt32(d) => d.get(index).map(|&v| f64::from(v)),
            TypedArray::Int8(d) => d.get(index).map(|&v| f64::from(v)),
            TypedArray::Int16(d) => d.get(index).map(|&v| f64::from(v)),
            TypedArray::Int32(d) => d.get(index).map(|&v| f64::from(v)),
            TypedArray::Float32(d) => d.get(index).map(|&v| f64::from(v)),
            TypedArray::Float64(d) => d.get(index).copied(),
            _ => return Err(RasterError::Unsupported("the pixel type is not supported")),
        };
        value.ok_or(short)
    }
}
