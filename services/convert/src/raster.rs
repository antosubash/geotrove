//! Makes a Cloud-Optimized GeoTIFF on the web map grid.

use std::f64::consts::PI;
use std::fs;
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::job::{Failure, Tools};

pub const OUTPUT: &str = "raster.tif";

const DAMAGED: &str = "This file is damaged or is not a GeoTIFF";

/// Half the width of the web map, in metres.
const HALF_WORLD: f64 = 20_037_508.342_789_244;
const TILE_PIXELS: f64 = 256.0;
/// The last zoom level that GDAL's web map grid has.
const LAST_ZOOM: f64 = 24.0;

/// Enough for good percentiles, and 64 MB in memory.
const SAMPLE_PIXELS: u64 = 4_000_000;

/// What `gdalinfo -json` says about a raster.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    size: [u64; 2],
    coordinate_system: Option<CoordinateSystem>,
    geo_transform: Option<[f64; 6]>,
    #[serde(default)]
    bands: Vec<Band>,
}

#[derive(Deserialize)]
pub struct CoordinateSystem {
    #[serde(default)]
    wkt: String,
}

impl CoordinateSystem {
    /// GDAL gives a made-up system to files that name none, and a drawing or a building may have
    /// one that is not tied to the Earth.
    pub fn is_on_earth(&self) -> bool {
        let (kind, rest) = self.wkt.split_once('[').unwrap_or_default();
        !matches!(kind, "" | "ENGCRS" | "ENGINEERINGCRS" | "LOCAL_CS") && !rest.starts_with("\"Undefined ")
    }

    /// Such as `EPSG:3035`, or the whole definition if the system has no such code.
    pub fn name(&self) -> String {
        // Parts of a system have codes too, but only its own is followed by just two brackets.
        let code = || {
            let (_, id) = self.wkt.strip_suffix("]]")?.rsplit_once("ID[\"")?;
            let (authority, code) = id.split_once("\",")?;
            let code = code.trim_matches('"');
            code.chars()
                .all(|letter| letter.is_ascii_alphanumeric())
                .then(|| format!("{authority}:{code}"))
        };
        code().unwrap_or_else(|| self.wkt.clone())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Band {
    #[serde(rename = "type")]
    pixel_type: String,
    #[serde(default)]
    color_interpretation: String,
    no_data_value: Option<Value>,
    mask: Option<Mask>,
    #[serde(default)]
    overviews: Vec<Overview>,
    minimum: Option<f64>,
    maximum: Option<f64>,
}

#[derive(Deserialize)]
struct Mask {
    #[serde(default)]
    flags: Vec<String>,
}

#[derive(Deserialize)]
struct Overview {
    size: [u64; 2],
}

impl Band {
    fn is_alpha(&self) -> bool {
        self.color_interpretation == "Alpha"
    }

    /// A mask of its own, not one that GDAL derives from no-data or alpha.
    fn has_mask(&self) -> bool {
        self.mask
            .as_ref()
            .is_some_and(|mask| mask.flags == ["PER_DATASET"] || mask.flags.is_empty())
    }

    fn no_data(&self) -> Option<f64> {
        match self.no_data_value.as_ref()? {
            // JSON has no NaN, so GDAL writes it as text.
            Value::String(text) => text.parse().ok(),
            number => number.as_f64(),
        }
    }
}

struct PixelType {
    name: &'static str,
    bytes: u64,
    /// The smallest and largest value of a whole-number type.
    range: Option<(f64, f64)>,
}

fn pixel_type(gdal_name: &str) -> Result<PixelType, Failure> {
    let (name, bytes, range) = match gdal_name {
        "Byte" | "UInt8" => ("uint8", 1, Some((0.0, f64::from(u8::MAX)))),
        "Int8" => ("int8", 1, Some((f64::from(i8::MIN), f64::from(i8::MAX)))),
        "UInt16" => ("uint16", 2, Some((0.0, f64::from(u16::MAX)))),
        "Int16" => ("int16", 2, Some((f64::from(i16::MIN), f64::from(i16::MAX)))),
        "UInt32" => ("uint32", 4, Some((0.0, f64::from(u32::MAX)))),
        "Int32" => ("int32", 4, Some((f64::from(i32::MIN), f64::from(i32::MAX)))),
        "Float32" => ("float32", 4, None),
        "Float64" => ("float64", 8, None),
        _ => return Err(Failure::refused("This file uses a pixel type that is not supported")),
    };
    Ok(PixelType { name, bytes, range })
}

/// How the output tells empty pixels from data. Conversion adds empty pixels at the edges, so
/// every output needs a way.
#[derive(Clone, Copy)]
enum EmptyPixels {
    AsInSource,
    NotANumber,
    NewAlphaBand,
}

impl EmptyPixels {
    fn choose(bands: &[Band], range: Option<(f64, f64)>) -> Self {
        if bands.iter().any(Band::is_alpha) {
            return Self::AsInSource;
        }
        if bands.iter().any(Band::has_mask) {
            return Self::NewAlphaBand;
        }
        let no_data = bands.first().and_then(Band::no_data);
        match (no_data, range) {
            (Some(_), None) => Self::AsInSource,
            (None, None) => Self::NotANumber,
            // Some files name a value that their pixel type cannot hold, which marks nothing.
            (Some(value), Some((min, max))) if value.fract() == 0.0 && (min..=max).contains(&value) => Self::AsInSource,
            (_, Some(_)) => Self::NewAlphaBand,
        }
    }

    fn options(self) -> &'static [&'static str] {
        match self {
            Self::AsInSource => &["-co", "ADD_ALPHA=NO"],
            Self::NotANumber => &["-co", "ADD_ALPHA=NO", "-a_nodata", "nan"],
            Self::NewAlphaBand => &["-co", "ADD_ALPHA=YES", "-a_nodata", "none"],
        }
    }
}

pub struct Plan {
    /// The uncompressed size of the output, without overviews.
    pub bytes: u64,
    zoom: u32,
    bounds: [f64; 4],
    empty_pixels: EmptyPixels,
    source: Source,
}

/// What the original says about itself, which the map copy no longer shows.
#[derive(Clone, Serialize)]
struct Source {
    crs: String,
    width: u64,
    height: u64,
    /// Across and down, in the units of `crs`.
    pixel_size: [f64; 2],
}

pub fn plan(tools: &Tools) -> Result<Plan, Failure> {
    let source = info(tools, &["-if", "GTiff", "/source/source.tif"])?;
    let first = source.bands.first().ok_or_else(|| Failure::refused(DAMAGED))?;
    let pixels = pixel_type(&first.pixel_type)?;
    let system = source.coordinate_system.as_ref();
    let system = system
        .filter(|system| system.is_on_earth())
        .ok_or_else(|| Failure::refused("This file has no coordinate system"))?;
    let [_, across_x, down_x, _, across_y, down_y] = source
        .geo_transform
        .ok_or_else(|| Failure::refused("This file does not say where on the map it belongs"))?;
    let empty_pixels = EmptyPixels::choose(&source.bands, pixels.range);

    // Describes the reprojected raster without reading a pixel.
    let warp = ["-if", "GTiff", "-of", "VRT", "-t_srs", "EPSG:3857"];
    let warped = tools.run("gdalwarp", &[&warp[..], &["/source/source.tif", "warped.vrt"]].concat())?;
    if warped.code != 0 {
        return Err(Failure::refused("This file cannot be placed on the web map"));
    }
    let warped = info(tools, &["warped.vrt"])?;
    let grid = Grid::of(&warped).ok_or_else(|| Failure::refused("This file cannot be placed on the web map"))?;

    let bands = source.bands.len() as u64 + u64::from(matches!(empty_pixels, EmptyPixels::NewAlphaBand));
    Ok(Plan {
        bytes: grid.pixels.saturating_mul(bands).saturating_mul(pixels.bytes),
        zoom: grid.zoom,
        bounds: grid.bounds,
        empty_pixels,
        source: Source {
            crs: system.name(),
            width: source.size[0],
            height: source.size[1],
            pixel_size: [across_x.hypot(across_y), down_x.hypot(down_y)],
        },
    })
}

/// Where a raster lies on the web map.
struct Grid {
    zoom: u32,
    /// Of all map tiles that it touches.
    pixels: u64,
    bounds: [f64; 4],
}

impl Grid {
    fn of(warped: &Info) -> Option<Self> {
        let [west, pixel, _, north, _, _] = warped.geo_transform?;
        let east = west + pixel * warped.size[0] as f64;
        let south = north - pixel * warped.size[1] as f64;
        if !(pixel > 0.0 && [west, east, south, north].iter().all(|edge| edge.is_finite())) {
            return None;
        }

        let zoom = (2.0 * HALF_WORLD / TILE_PIXELS / pixel)
            .log2()
            .round()
            .clamp(0.0, LAST_ZOOM);
        let tile = 2.0 * HALF_WORLD / zoom.exp2();
        let tiles = |from: f64, to: f64| ((to / tile).ceil() - (from / tile).floor()).max(1.0);
        // The grid starts at a corner of the world, half a world away from 0.
        let across = tiles(west + HALF_WORLD, east + HALF_WORLD);
        let down = tiles(HALF_WORLD - north, HALF_WORLD - south);

        let longitude = |x: f64| (x / HALF_WORLD * 180.0).clamp(-180.0, 180.0);
        let latitude = |y: f64| {
            (y.clamp(-HALF_WORLD, HALF_WORLD) / HALF_WORLD * PI)
                .sinh()
                .atan()
                .to_degrees()
        };
        Some(Self {
            zoom: zoom as u32,
            // Stops at the largest number instead of wrapping around.
            pixels: (across * down * TILE_PIXELS * TILE_PIXELS) as u64,
            bounds: [longitude(west), latitude(south), longitude(east), latitude(north)],
        })
    }
}

#[derive(Serialize)]
pub struct Meta {
    bands: usize,
    dtype: &'static str,
    /// As GDAL writes it: a number, or a text such as "NaN".
    nodata: Option<Value>,
    alpha: bool,
    min: f64,
    max: f64,
    minzoom: u32,
    maxzoom: u32,
    bounds: [f64; 4],
    source: Source,
}

pub fn convert(tools: &Tools, plan: &Plan) -> Result<Meta, Failure> {
    let zoom = format!("ZOOM_LEVEL={}", plan.zoom);
    let mut args = vec!["-if", "GTiff", "-of", "COG"];
    for option in [
        "TILING_SCHEME=GoogleMapsCompatible",
        &zoom,
        "BLOCKSIZE=256",
        "COMPRESS=ZSTD",
        "PREDICTOR=YES",
        "BIGTIFF=YES",
        "NUM_THREADS=ALL_CPUS",
        "RESAMPLING=NEAREST",
    ] {
        args.extend(["-co", option]);
    }
    args.extend(plan.empty_pixels.options());
    args.extend(["/source/source.tif", OUTPUT]);
    if tools.run("gdal_translate", &args)?.code != 0 {
        return Err(Failure::refused(DAMAGED));
    }

    let output = info(tools, &[OUTPUT])?;
    let first = output.bands.first().ok_or_else(|| Failure::refused(DAMAGED))?;
    let (min, max) = value_range(tools, &output, first)?;
    Ok(Meta {
        bands: output.bands.len(),
        dtype: pixel_type(&first.pixel_type)?.name,
        nodata: first.no_data_value.clone(),
        alpha: output.bands.iter().any(Band::is_alpha),
        min,
        max,
        minzoom: plan.zoom.saturating_sub(first.overviews.len() as u32),
        maxzoom: plan.zoom,
        bounds: plan.bounds,
        source: plan.source.clone(),
    })
}

/// The 2nd and 98th percentiles of the first band.
fn value_range(tools: &Tools, output: &Info, first: &Band) -> Result<(f64, f64), Failure> {
    const SAMPLE: &str = "tmp/sample";
    // GDAL makes a mask from an alpha band only if the pixels are 8 or 16-bit whole numbers.
    let alpha = output.bands.iter().position(Band::is_alpha);
    let counts = alpha.map_or_else(|| "mask".to_owned(), |band| (band + 1).to_string());
    let pixels = |size: [u64; 2]| size[0].saturating_mul(size[1]);
    let finest_small_one = first
        .overviews
        .iter()
        .position(|overview| pixels(overview.size) <= SAMPLE_PIXELS);
    let (level, size) = match finest_small_one.or(first.overviews.len().checked_sub(1)) {
        Some(level) if pixels(output.size) > SAMPLE_PIXELS => (level.to_string(), first.overviews[level].size),
        _ => ("NONE".to_owned(), output.size),
    };
    let mut args = vec!["-of", "ENVI", "-ot", "Float64", "-b", "1", "-b", &counts];
    args.extend(["-co", "INTERLEAVE=BSQ", "-ovr"]);
    args.extend([level.as_str(), OUTPUT, SAMPLE]);
    if tools.run("gdal_translate", &args)?.code != 0 {
        return Err(io::Error::other("cannot read back the output").into());
    }

    // First all values, then for each value whether it counts.
    let sample = tools.work().join(SAMPLE);
    let about = fs::symlink_metadata(&sample)?;
    if !about.is_file() || about.len() != pixels(size).saturating_mul(16) {
        return Err(io::Error::other("the sample has the wrong size").into());
    }
    let sample = fs::read(sample)?;
    let (numbers, _) = sample.as_chunks::<8>();
    let (values, counts) = numbers.split_at(numbers.len() / 2);
    let mut values: Vec<f64> = values
        .iter()
        .zip(counts)
        .filter(|(_, counts)| f64::from_ne_bytes(**counts) != 0.0)
        .map(|(value, _)| f64::from_ne_bytes(*value))
        .filter(|value| value.is_finite())
        .collect();
    if values.is_empty() {
        return full_range(tools);
    }
    let mut percentile = |part: f64| {
        let position = ((values.len() - 1) as f64 * part).round() as usize;
        *values.select_nth_unstable_by(position, f64::total_cmp).1
    };
    Ok((percentile(0.02), percentile(0.98)))
}

/// Reads every pixel, because the overview has missed the few that hold data.
fn full_range(tools: &Tools) -> Result<(f64, f64), Failure> {
    let output = info(tools, &["-stats", OUTPUT])?;
    let is_blank = |band: &Band| band.is_alpha() && band.maximum == Some(0.0);
    let first = output.bands.first();
    first
        .filter(|_| !output.bands.iter().any(is_blank))
        .and_then(|band| band.minimum.zip(band.maximum))
        .ok_or_else(|| Failure::refused("This file has nothing to show on a map"))
}

fn info(tools: &Tools, args: &[&str]) -> Result<Info, Failure> {
    let finished = tools.run("gdalinfo", &[&["-json"], args].concat())?;
    if finished.code != 0 {
        return Err(Failure::refused(DAMAGED));
    }
    serde_json::from_slice(&finished.output).map_err(|error| Failure::Broken(error.into()))
}
