//! Makes map-ready files from `tests/data/` with GDAL, and reads them back with GDAL.

// Each test file uses its own part of these.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use geotrove_tiles::{Cog, Level, Window};
use object_store::local::LocalFileSystem;
use tempfile::TempDir;

pub const HALF_WORLD: f64 = 20_037_508.342_789_244;

pub fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/data")
        .join(name)
}

fn run(program: &str, args: &[&str], stdin: &str) -> String {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{program} is needed for these tests (install GDAL): {error}"));
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

pub fn gdal(program: &str, args: &[&str]) -> String {
    run(program, args, "")
}

pub fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// The converter empties these, because the reader cannot take every text in them.
const TEXT_TAGS: [&str; 7] = [
    "TIFFTAG_DOCUMENTNAME=",
    "TIFFTAG_IMAGEDESCRIPTION=",
    "TIFFTAG_SOFTWARE=",
    "TIFFTAG_DATETIME=",
    "TIFFTAG_ARTIST=",
    "TIFFTAG_HOSTCOMPUTER=",
    "TIFFTAG_COPYRIGHT=",
];

/// Converts a raster the way the converter does (see the build plan, Task 4).
pub fn convert(source: &Path, target: &Path, empty_pixels: &[&str]) {
    let mut args = vec![
        "-q",
        "-if",
        "GTiff",
        "-of",
        "COG",
        "-co",
        "TILING_SCHEME=GoogleMapsCompatible",
        "-co",
        "COMPRESS=ZSTD",
        "-co",
        "PREDICTOR=YES",
        "-co",
        "BIGTIFF=YES",
        "-co",
        "RESAMPLING=NEAREST",
        "-co",
        "OVERVIEWS=IGNORE_EXISTING",
    ];
    for tag in TEXT_TAGS {
        args.extend(["-mo", tag]);
    }
    args.extend_from_slice(empty_pixels);
    args.extend([path(source), path(target)]);
    gdal("gdal_translate", &args);
}

pub const HAS_NODATA: &[&str] = &["-co", "ADD_ALPHA=NO"];
pub const DECIMAL: &[&str] = &["-co", "ADD_ALPHA=NO", "-a_nodata", "nan"];
pub const WHOLE: &[&str] = &["-co", "ADD_ALPHA=YES"];

pub async fn open(file: &Path) -> Cog {
    let store = Arc::new(LocalFileSystem::new_with_prefix(file.parent().unwrap()).unwrap());
    let name = file.file_name().unwrap().to_str().unwrap();
    Cog::open(store, name.into()).await.unwrap()
}

/// One overview level as GDAL reads it: band after band, row after row.
pub struct Reference {
    pub width: usize,
    pub height: usize,
    values: Vec<f64>,
}

impl Reference {
    pub fn read(file: &Path, level: usize, width: u32, height: u32) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("raw.bin");
        let overview = format!("OVERVIEW_LEVEL={}", level.wrapping_sub(1));
        let mut args = vec!["-q", "-of", "ENVI", "-ot", "Float64", "-co", "INTERLEAVE=BSQ"];
        if level > 0 {
            args.extend(["-oo", &overview]);
        }
        args.extend([path(file), path(&raw)]);
        gdal("gdal_translate", &args);
        let bytes = std::fs::read(&raw).unwrap();
        let values = bytes.as_chunks::<8>().0.iter().map(|&b| f64::from_le_bytes(b));
        Self {
            width: width as usize,
            height: height as usize,
            values: values.collect(),
        }
    }

    pub fn at(&self, band: usize, col: usize, row: usize) -> f64 {
        self.values[(band * self.height + row) * self.width + col]
    }
}

pub fn same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// The alpha and first value of one pixel of a window.
pub fn pixel(window: &Window, col: usize, row: usize) -> (u8, f64) {
    let at = row * 256 + col;
    (window.alpha()[at], window.values()[at * window.channels()])
}

/// A small fixed-seed generator, so a failure can be repeated.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((self.0 >> 33) as usize) % n
    }
}

pub fn gdal_with_input(program: &str, args: &[&str], input: &str) -> String {
    run(program, args, input)
}

/// A map-ready file made from a shared test file, in a folder of its own.
pub fn ready(source: &str, empty_pixels: &[&str]) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("raster.tif");
    convert(&data(source), &target, empty_pixels);
    (dir, target)
}

/// The same, after changing the source with `gdalwarp` or `gdal_translate` first.
pub fn changed(source: &str, program: &str, change: &[&str], empty_pixels: &[&str]) -> (TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let between = dir.path().join("source.tif");
    let target = dir.path().join("raster.tif");
    let mut args = vec!["-q"];
    args.extend_from_slice(change);
    let original = data(source);
    args.extend([path(&original), path(&between)]);
    gdal(program, &args);
    convert(&between, &target, empty_pixels);
    (dir, between, target)
}

/// Every map tile at `level.zoom` that overlaps the level.
pub fn tiles_over(level: &Level) -> Vec<(u32, u32)> {
    let range = |start: f64, size: u32| (start as u32 / 256)..=((start as u32 + size - 1) / 256);
    range(level.top, level.height)
        .flat_map(|y| range(level.left, level.width).map(move |x| (x, y)))
        .collect()
}

/// The RGBA pixels of a PNG and its size.
pub fn decode(png: &[u8]) -> (Vec<u8>, (u32, u32)) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (pixels, (info.width, info.height))
}

/// The place of the data in degrees, as GDAL says.
pub fn bounds_of(file: &Path) -> [f64; 4] {
    let info: String = gdal("gdalinfo", &["-json", path(file)]);
    let extent = info.split("\"wgs84Extent\"").nth(1).unwrap();
    let numbers: Vec<f64> = extent
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter_map(|text| text.parse().ok())
        .take(8)
        .collect();
    let of = |odd: usize| numbers.iter().skip(odd).step_by(2).copied();
    [
        of(0).fold(f64::MAX, f64::min),
        of(1).fold(f64::MAX, f64::min),
        of(0).fold(f64::MIN, f64::max),
        of(1).fold(f64::MIN, f64::max),
    ]
}
