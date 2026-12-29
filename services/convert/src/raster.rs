//! Makes a Cloud-Optimized GeoTIFF on the web map grid.

use std::collections::HashMap;
use std::fs;
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::grid::Grid;
use crate::job::{Failure, Tools};

mod classes;

pub const OUTPUT: &str = "raster.tif";

const DAMAGED: &str = "This file is damaged or is not a GeoTIFF";
const OTHER_OVERVIEWS: &str =
    "This file names another file for its overviews. Save it without them, because the map gets its own";
pub const NOTHING_TO_SHOW: &str = "This file has nothing to show on a map";

/// The source with only the bands that the map draws.
pub const PICKED: &str = "picked.vrt";

/// What reads `picked.vrt` and the source that it names, which is a GeoTIFF or, for NetCDF, an ENVI file.
pub const PICKED_DRIVERS: &[&str] = &["VRT", "GTiff", "ENVI"];

/// Emptied, because the tile code cannot read a file with an accent in one of them.
const TEXT_TAGS: [&str; 7] = [
    "TIFFTAG_DOCUMENTNAME=",
    "TIFFTAG_IMAGEDESCRIPTION=",
    "TIFFTAG_SOFTWARE=",
    "TIFFTAG_DATETIME=",
    "TIFFTAG_ARTIST=",
    "TIFFTAG_HOSTCOMPUTER=",
    "TIFFTAG_COPYRIGHT=",
];

/// Enough for good percentiles, and 64 MB in memory.
const SAMPLE_PIXELS: u64 = 4_000_000;

/// What `gdalinfo -json` says about a raster.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub size: [u64; 2],
    pub coordinate_system: Option<CoordinateSystem>,
    pub geo_transform: Option<[f64; 6]>,
    #[serde(default)]
    bands: Vec<Band>,
    /// By domain.
    #[serde(default)]
    metadata: HashMap<String, Value>,
}

#[derive(Deserialize)]
pub struct CoordinateSystem {
    #[serde(default)]
    pub wkt: String,
    pub projjson: Option<serde_json::Value>,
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
pub enum EmptyPixels {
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
            Self::AsInSource => &[],
            Self::NotANumber => &["-srcnodata", "nan", "-dstnodata", "nan"],
            Self::NewAlphaBand => &["-srcnodata", "none", "-dstalpha"],
        }
    }
}

pub struct Plan {
    /// The uncompressed size of the output, without overviews.
    pub bytes: u64,
    grid: Grid,
    empty_pixels: EmptyPixels,
    source: Source,
}

/// What the original says about itself, which the map copy no longer shows.
#[derive(Clone, Serialize)]
pub struct Source {
    pub crs: String,
    pub bands: usize,
    pub width: u64,
    pub height: u64,
    /// Across and down, in the units of `crs`.
    pub pixel_size: [f64; 2],
}

pub fn plan(tools: &Tools) -> Result<Plan, Failure> {
    let source = info(
        tools,
        &["GTiff"],
        &["-mdd", "OVERVIEWS", "-if", "GTiff", "/source/source.tif"],
    )?;
    // Only the GeoTIFF driver opens an upload, but the next steps also have the one of `picked.vrt`.
    if source.metadata.contains_key("OVERVIEWS") {
        return Err(Failure::refused(OTHER_OVERVIEWS));
    }
    let first = source.bands.first().ok_or_else(|| Failure::refused(DAMAGED))?;
    let pixels = pixel_type(&first.pixel_type)?;
    let system = source.coordinate_system.as_ref();
    let system = system
        .filter(|system| system.is_on_earth())
        .ok_or_else(|| Failure::refused("This file has no coordinate system"))?;
    let described = Source::of(&source, system, source.bands.len())?;
    let empty_pixels = EmptyPixels::choose(&source.bands, pixels.range);

    let kept = kept_bands(&source.bands);
    let mut pick = vec!["-if", "GTiff", "-of", "VRT"];
    for band in &kept {
        pick.extend(["-b", band]);
    }
    // GDAL reads a system whose name is not UTF-8, but newer versions do not reproject from it.
    let repaired = system.wkt.replace(char::REPLACEMENT_CHARACTER, "?");
    if repaired != system.wkt {
        pick.extend(["-a_srs", &repaired]);
    }
    pick.extend(["/source/source.tif", PICKED]);
    if tools.gdal(PICKED_DRIVERS, "gdal_translate", &pick)?.code != 0 {
        return Err(Failure::refused(DAMAGED));
    }

    let grid = Grid::of(tools, &source)?;
    let bands = kept.len() as u64 + u64::from(matches!(empty_pixels, EmptyPixels::NewAlphaBand));
    Ok(Plan {
        bytes: grid.pixels().saturating_mul(bands).saturating_mul(pixels.bytes),
        grid,
        empty_pixels,
        source: described,
    })
}

impl Source {
    fn of(source: &Info, system: &CoordinateSystem, bands: usize) -> Result<Self, Failure> {
        // Keep this before `picked.vrt` is made. Without a place of its own, GDAL follows what the
        // file says about geolocation arrays, which may name other files.
        let [_, across_x, down_x, _, across_y, down_y] = source
            .geo_transform
            .ok_or_else(|| Failure::refused("This file does not say where on the map it belongs"))?;
        Ok(Self {
            crs: system.name(),
            bands,
            width: source.size[0],
            height: source.size[1],
            pixel_size: [across_x.hypot(across_y), down_x.hypot(down_y)],
        })
    }
}

/// The numbers of the bands that the map draws. The others would only make tiles slower.
fn kept_bands(bands: &[Band]) -> Vec<String> {
    let colours = ["Red", "Green", "Blue"];
    let is_kept = |(index, band): &(usize, &Band)| {
        let is_colour = |(band, colour): (&Band, &str)| band.color_interpretation == colour;
        let drawn = if bands.iter().zip(colours).all(is_colour) { 3 } else { 1 };
        bands.len() <= 4 || *index < drawn || band.is_alpha()
    };
    let kept = bands.iter().enumerate().filter(is_kept);
    kept.map(|(index, _)| (index + 1).to_string()).collect()
}

#[derive(Serialize)]
pub struct Meta {
    pub bands: usize,
    pub dtype: &'static str,
    /// As GDAL writes it: a number, or a text such as "NaN".
    pub nodata: Option<Value>,
    pub alpha: bool,
    pub min: f64,
    pub max: f64,
    pub minzoom: u32,
    pub maxzoom: u32,
    pub bounds: [f64; 4],
    pub source: Source,
    /// The classes that the file brings along.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<classes::Class>,
}

pub fn convert(tools: &Tools, plan: &Plan) -> Result<Meta, Failure> {
    warp(tools, &plan.grid, plan.empty_pixels)?;
    write_map(tools, &plan.grid, OUTPUT)?;

    let output = info(tools, &["GTiff"], &[OUTPUT])?;
    let mut values = sample(tools, OUTPUT, &output)?;
    let range = match percentiles(&mut values) {
        Some(range) => range,
        None => full_range(tools, OUTPUT)?.ok_or_else(|| Failure::refused(NOTHING_TO_SHOW))?,
    };
    let mut meta = describe(&output, &plan.grid, plan.source.clone(), range)?;
    if plan.source.bands == 1 {
        meta.classes = classes::of(tools)?;
    }
    Ok(meta)
}

/// What the app is told about a map that was made from the given source.
pub fn meta(tools: &Tools, map: &str, grid: &Grid, source: &Info, range: (f64, f64)) -> Result<Meta, Failure> {
    let system = source
        .coordinate_system
        .as_ref()
        .ok_or_else(|| Failure::refused(DAMAGED))?;
    let source = Source::of(source, system, source.bands.len())?;
    describe(&info(tools, &["GTiff"], &[map])?, grid, source, range)
}

fn describe(output: &Info, grid: &Grid, source: Source, (min, max): (f64, f64)) -> Result<Meta, Failure> {
    let first = output.bands.first().ok_or_else(|| Failure::refused(DAMAGED))?;
    Ok(Meta {
        bands: output.bands.len(),
        dtype: pixel_type(&first.pixel_type)?.name,
        nodata: first.no_data_value.clone(),
        alpha: output.bands.iter().any(Band::is_alpha),
        min,
        max,
        minzoom: grid.zoom.saturating_sub(first.overviews.len() as u32),
        maxzoom: grid.zoom,
        bounds: grid.bounds,
        source,
        classes: Vec::new(),
    })
}

/// Sets up `warped.vrt`, which shows `picked.vrt` on the grid of the web map.
pub fn warp(tools: &Tools, grid: &Grid, empty_pixels: EmptyPixels) -> Result<(), Failure> {
    let ([west, south, east, north], pixel) = grid.in_metres();
    let mut warp = vec!["-overwrite", "-of", "VRT", "-t_srs", "EPSG:3857", "-r", "near"];
    warp.extend(["-te", &west, &south, &east, &north, "-tr", &pixel, &pixel]);
    warp.extend(["-wo", "NUM_THREADS=ALL_CPUS"]);
    warp.extend(empty_pixels.options());
    warp.extend([PICKED, "warped.vrt"]);
    if tools.gdal(PICKED_DRIVERS, "gdalwarp", &warp)?.code != 0 {
        return Err(Failure::refused(DAMAGED));
    }
    Ok(())
}

/// Writes what `warped.vrt` shows as a Cloud-Optimized GeoTIFF.
pub fn write_map(tools: &Tools, grid: &Grid, output: &str) -> Result<(), Failure> {
    let zoom = format!("ZOOM_LEVEL={}", grid.zoom);
    let mut args = vec!["-of", "COG"];
    for option in [
        "TILING_SCHEME=GoogleMapsCompatible",
        &zoom,
        "BLOCKSIZE=256",
        "COMPRESS=ZSTD",
        "PREDICTOR=YES",
        "BIGTIFF=YES",
        "NUM_THREADS=ALL_CPUS",
        "RESAMPLING=NEAREST",
        // The tile code needs each overview to halve the one before.
        "OVERVIEWS=IGNORE_EXISTING",
        // The step before has added one where it is needed.
        "ADD_ALPHA=NO",
    ] {
        args.extend(["-co", option]);
    }
    for tag in TEXT_TAGS {
        args.extend(["-mo", tag]);
    }
    args.extend(["warped.vrt", output]);
    let drivers = [PICKED_DRIVERS, &["COG"]].concat();
    if tools.gdal(&drivers, "gdal_translate", &args)?.code != 0 {
        return Err(Failure::refused(DAMAGED));
    }
    Ok(())
}

/// Values of the first band of a map that hold data, from an overview that is small enough.
fn sample(tools: &Tools, map: &str, output: &Info) -> Result<Vec<f64>, Failure> {
    const SAMPLE: &str = "sample";
    let first = output.bands.first().ok_or_else(|| Failure::refused(DAMAGED))?;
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
    args.extend([level.as_str(), map, SAMPLE]);
    if tools.gdal(&["GTiff", "ENVI"], "gdal_translate", &args)?.code != 0 {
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
    Ok(values
        .iter()
        .zip(counts)
        .filter(|(_, counts)| f64::from_ne_bytes(**counts) != 0.0)
        .map(|(value, _)| f64::from_ne_bytes(*value))
        .filter(|value| value.is_finite())
        .collect())
}

/// The 2nd and 98th percentiles. Nothing if there are no values.
pub fn percentiles(values: &mut [f64]) -> Option<(f64, f64)> {
    let last = values.len().checked_sub(1)?;
    let mut percentile = |part: f64| {
        let position = (last as f64 * part).round() as usize;
        *values.select_nth_unstable_by(position, f64::total_cmp).1
    };
    Some((percentile(0.02), percentile(0.98)))
}

/// Reads every pixel, because the overview has missed the few that hold data. Nothing if none does.
fn full_range(tools: &Tools, map: &str) -> Result<Option<(f64, f64)>, Failure> {
    let output = info(tools, &["GTiff"], &["-stats", map])?;
    let is_blank = |band: &Band| band.is_alpha() && band.maximum == Some(0.0);
    let first = output.bands.first();
    Ok(first
        .filter(|_| !output.bands.iter().any(is_blank))
        .and_then(|band| band.minimum.zip(band.maximum)))
}

pub fn info(tools: &Tools, drivers: &[&str], args: &[&str]) -> Result<Info, Failure> {
    let finished = tools.gdal(drivers, "gdalinfo", &[&["-json"], args].concat())?;
    if finished.code != 0 {
        return Err(Failure::refused(DAMAGED));
    }
    finished.json().ok_or_else(|| Failure::refused(DAMAGED))
}
