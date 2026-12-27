mod support;

use std::path::{Path, PathBuf};

use geotrove_tiles::{Cog, Level, Ramp, RasterError, Style, read_window, tile, tile_window};
use support::*;
use tempfile::TempDir;

/// A map-ready file made from a shared test file, in a folder of its own.
fn ready(source: &str, empty_pixels: &[&str]) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("raster.tif");
    convert(&data(source), &target, empty_pixels);
    (dir, target)
}

/// The same, after changing the source with `gdalwarp` or `gdal_translate` first.
fn changed(source: &str, program: &str, change: &[&str], empty_pixels: &[&str]) -> (TempDir, PathBuf, PathBuf) {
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
fn tiles_over(level: &Level) -> Vec<(u32, u32)> {
    let range = |start: f64, size: u32| (start as u32 / 256)..=((start as u32 + size - 1) / 256);
    range(level.top, level.height)
        .flat_map(|y| range(level.left, level.width).map(move |x| (x, y)))
        .collect()
}

/// Compares every tile of every level with what GDAL reads there.
async fn assert_all_levels_match_gdal(cog: &Cog, file: &Path) {
    for (index, level) in cog.levels().iter().enumerate() {
        let reference = Reference::read(file, index, level.width, level.height);
        for (x, y) in tiles_over(level) {
            let window = tile_window(level.zoom, x, y, level).unwrap();
            let read = read_window(cog, index, window).await.unwrap();
            for row in 0..256 {
                for col in 0..256 {
                    let at_col = window.x0 as i64 + col as i64;
                    let at_row = window.y0 as i64 + row as i64;
                    let inside =
                        (0..reference.width as i64).contains(&at_col) && (0..reference.height as i64).contains(&at_row);
                    let (alpha, _) = pixel(&read, col, row);
                    if !inside {
                        assert_eq!(alpha, 0, "outside, level {index} tile {x}/{y} pixel {col},{row}");
                        continue;
                    }
                    for channel in 0..read.channels() {
                        let got = read.values()[(row * 256 + col) * read.channels() + channel];
                        let want = reference.at(channel, at_col as usize, at_row as usize);
                        assert!(
                            same(got, want),
                            "level {index} tile {x}/{y} pixel {col},{row} band {channel}: {got} != {want}"
                        );
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn window_spans_four_blocks() {
    // A cut-out whose overviews start half a block away from the map tile edges, both ways.
    let (_dir, _, file) = changed(
        "satellite-red-uint16.tif",
        "gdal_translate",
        &["-srcwin", "300", "300", "212", "212", "-outsize", "600%", "600%"],
        HAS_NODATA,
    );
    let cog = open(&file).await;

    let level = cog.levels()[1];
    assert_eq!((level.left % 256.0, level.top % 256.0), (128.0, 128.0));
    assert!(
        level.width > 128 && level.height > 128,
        "a tile must cross both block edges"
    );

    assert_all_levels_match_gdal(&cog, &file).await;
}

#[tokio::test]
async fn values_match_gdal() {
    let cases = [
        ("landcover-classes-uint8.tif", None, HAS_NODATA),
        ("elevation-float32.tif", Some("Int16"), WHOLE),
        ("satellite-red-uint16.tif", None, HAS_NODATA),
        ("elevation-float32.tif", None, DECIMAL),
    ];
    for (source, pixel_type, empty_pixels) in cases {
        let change: Vec<&str> = pixel_type.map(|t| vec!["-ot", t]).unwrap_or_default();
        let (_dir, _, file) = changed(source, "gdal_translate", &change, empty_pixels);
        let cog = open(&file).await;
        let level = cog.levels()[0];
        let reference = Reference::read(&file, 0, level.width, level.height);
        let mut random = Random(7);
        for _ in 0..500 {
            let (col, row) = (random.below(level.width as usize), random.below(level.height as usize));
            let (wx, wy) = (level.left as usize + col, level.top as usize + row);
            let window = tile_window(level.zoom, (wx / 256) as u32, (wy / 256) as u32, &level).unwrap();
            let read = read_window(&cog, 0, window).await.unwrap();
            let (_, got) = pixel(&read, wx % 256, wy % 256);
            let want = reference.at(0, col, row);
            assert!(same(got, want), "{source} at {col},{row}: {got} != {want}");
        }
    }
}

#[tokio::test]
async fn values_match_the_original() {
    let (_dir, file) = ready("satellite-red-uint16.tif", HAS_NODATA);
    let original = data("satellite-red-uint16.tif");
    let cog = open(&file).await;
    let level = cog.levels()[0];
    let resolution = 2.0 * HALF_WORLD / 256.0 / f64::from(1u32 << level.zoom);
    let source = Reference::read(&original, 0, 512, 512);

    let mut random = Random(11);
    let mut picked = Vec::new();
    let mut points = String::new();
    while picked.len() < 500 {
        let (col, row) = (random.below(level.width as usize), random.below(level.height as usize));
        let (wx, wy) = (level.left as usize + col, level.top as usize + row);
        let window = tile_window(level.zoom, (wx / 256) as u32, (wy / 256) as u32, &level).unwrap();
        let read = read_window(&cog, 0, window).await.unwrap();
        let (alpha, value) = pixel(&read, wx % 256, wy % 256);
        if alpha == 0 {
            continue;
        }
        let east = -HALF_WORLD + (wx as f64 + 0.5) * resolution;
        let north = HALF_WORLD - (wy as f64 + 0.5) * resolution;
        points.push_str(&format!("{east} {north}\n"));
        picked.push(value);
    }

    // Where each point lies in the original, in its pixels.
    let at = support::gdal_with_input(
        "gdaltransform",
        &["-i", "-t_srs", "EPSG:3857", path(&original)],
        &points,
    );
    for (value, line) in picked.into_iter().zip(at.lines()) {
        let mut numbers = line.split_whitespace().map(|n| n.parse::<f64>().unwrap());
        let (col, row) = (numbers.next().unwrap() as i64, numbers.next().unwrap() as i64);
        let near = (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (c, r) = ((col + dx).clamp(0, 511), (row + dy).clamp(0, 511));
                source.at(0, c as usize, r as usize) == value
            })
        });
        assert!(near, "{value} is not within one pixel of {col},{row}");
    }
}

#[tokio::test]
async fn empty_pixels_are_transparent() {
    let utm = |nodata: &'static str| ["-t_srs", "EPSG:32633", "-dstnodata", nodata];
    let nodata = changed("elevation-float32.tif", "gdalwarp", &utm("-9999"), HAS_NODATA);
    let nan = changed("elevation-float32.tif", "gdalwarp", &utm("nan"), HAS_NODATA);
    // Neither has a no-data value: the edges that conversion adds must still be empty.
    let decimal = changed("elevation-float32.tif", "gdal_translate", &[], DECIMAL);
    let whole = changed(
        "satellite-red-uint16.tif",
        "gdal_translate",
        &["-a_nodata", "none", "-outsize", "300", "300"],
        WHOLE,
    );

    for (name, (_dir, _, file), empty) in [
        ("-9999", nodata, Some(-9999.0)),
        ("NaN", nan, Some(f64::NAN)),
        ("padded decimals", decimal, Some(f64::NAN)),
        ("padded whole numbers", whole, None),
    ] {
        let cog = open(&file).await;
        let level = cog.levels()[0];
        let reference = Reference::read(&file, 0, level.width, level.height);
        let (mut transparent, mut opaque) = (0, 0);
        for (x, y) in tiles_over(&level) {
            let window = tile_window(level.zoom, x, y, &level).unwrap();
            let read = read_window(&cog, 0, window).await.unwrap();
            for row in 0..256 {
                for col in 0..256 {
                    let (c, r) = (window.x0 as usize + col, window.y0 as usize + row);
                    if c >= reference.width || r >= reference.height {
                        continue;
                    }
                    let is_empty = match empty {
                        Some(value) => same(reference.at(0, c, r), value),
                        // The alpha band that conversion added.
                        None => reference.at(1, c, r) == 0.0,
                    };
                    let (alpha, _) = pixel(&read, col, row);
                    assert_eq!(alpha == 0, is_empty, "{name} at {c},{r}");
                    if is_empty {
                        transparent += 1;
                    } else {
                        opaque += 1;
                    }
                }
            }
        }
        assert!(
            transparent > 0 && opaque > 0,
            "{name}: {transparent} empty, {opaque} not"
        );
    }
}

#[tokio::test]
async fn levels_sit_where_gdal_puts_them() {
    // The elevation model says its values are points, not areas, which moves GDAL's corner by half a pixel.
    for (source, empty_pixels) in [
        ("elevation-float32.tif", DECIMAL),
        ("satellite-red-uint16.tif", HAS_NODATA),
    ] {
        let (_dir, file) = ready(source, empty_pixels);
        let level = open(&file).await.levels()[0];
        let resolution = 2.0 * HALF_WORLD / 256.0 / f64::from(1u32 << level.zoom);
        // Such as "Upper Left  ( 1702405.494, 6222585.599) (...)".
        let info = gdal("gdalinfo", &[path(&file)]);
        let corner = info.lines().find_map(|line| line.strip_prefix("Upper Left")).unwrap();
        let mut numbers = corner
            .split(['(', ',', ')'])
            .filter_map(|n| n.trim().parse::<f64>().ok());
        let (east, north) = (numbers.next().unwrap(), numbers.next().unwrap());

        assert!(
            (level.left - (east + HALF_WORLD) / resolution).abs() < 0.01,
            "{source}: {level:?}"
        );
        assert!(
            (level.top - (HALF_WORLD - north) / resolution).abs() < 0.01,
            "{source}: {level:?}"
        );
    }
}

#[tokio::test]
async fn outside_the_raster_is_empty() {
    let (_dir, file) = ready("elevation-float32.tif", DECIMAL);
    let cog = open(&file).await;
    let style = style(Ramp::Viridis);

    for (z, x, y) in [(10, 0, 0), (5, 31, 31), (20, 3, 3)] {
        assert!(tile(&cog, z, x, y, &style).await.unwrap().is_none(), "{z}/{x}/{y}");
    }
    // Tiles that cannot exist.
    for (z, x, y) in [(0, 1, 0), (3, 0, 8), (31, 0, 0), (255, 0, 0)] {
        assert!(tile(&cog, z, x, y, &style).await.unwrap().is_none(), "{z}/{x}/{y}");
    }
}

#[tokio::test]
async fn below_the_smallest_overview_still_draws() {
    let (_dir, file) = ready("elevation-float32.tif", DECIMAL);
    let cog = open(&file).await;

    let png = tile(&cog, 0, 0, 0, &style(Ramp::Viridis)).await.unwrap();

    let (pixels, _) = decode(&png.expect("an image at zoom 0"));
    assert!(pixels.chunks(4).any(|p| p[3] == 255));
}

#[tokio::test]
async fn above_the_full_resolution_still_draws() {
    let (_dir, file) = ready("elevation-float32.tif", DECIMAL);
    let cog = open(&file).await;
    let level = cog.levels()[0];
    // The middle of the raster, two zoom levels deeper than it has pixels for.
    let middle = |start: f64, size: u32| ((start + f64::from(size) / 2.0) * 4.0 / 256.0) as u32;
    let (x, y) = (middle(level.left, level.width), middle(level.top, level.height));

    let png = tile(&cog, level.zoom + 2, x, y, &style(Ramp::Grey)).await.unwrap();

    let (pixels, _) = decode(&png.expect("an image"));
    // Each source pixel covers a 4 by 4 square.
    let row = &pixels[..256 * 4];
    assert!(row.chunks(16).all(|square| square.chunks(4).all(|p| p == &square[..4])));
}

fn style(ramp: Ramp) -> Style {
    Style {
        min: 150.0,
        max: 1000.0,
        ramp,
    }
}

/// The RGBA pixels of a PNG and its size.
fn decode(png: &[u8]) -> (Vec<u8>, (u32, u32)) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (pixels, (info.width, info.height))
}

/// Draws the first full-resolution tile with data, and returns it with what it was read from.
async fn first_tile(cog: &Cog, style: &Style) -> (Vec<u8>, geotrove_tiles::Window) {
    let level = cog.levels()[0];
    for (x, y) in tiles_over(&level) {
        if let Some(png) = tile(cog, level.zoom, x, y, style).await.unwrap() {
            let window = tile_window(level.zoom, x, y, &level).unwrap();
            let (pixels, size) = decode(&png);
            assert_eq!(size, (256, 256));
            return (pixels, read_window(cog, 0, window).await.unwrap());
        }
    }
    panic!("no tile has data");
}

#[tokio::test]
async fn ramps_run_from_min_to_max() {
    let (_dir, file) = ready("elevation-float32.tif", DECIMAL);
    let cog = open(&file).await;

    for (ramp, colour) in [
        (Ramp::Viridis, Some(colorous::VIRIDIS)),
        (Ramp::Magma, Some(colorous::MAGMA)),
        (Ramp::Grey, None),
    ] {
        let style = style(ramp);
        let (pixels, window) = first_tile(&cog, &style).await;
        for (index, drawn) in pixels.chunks(4).enumerate() {
            let value = window.values()[index];
            if window.alpha()[index] == 0 {
                assert_eq!(drawn[3], 0);
                continue;
            }
            let t = ((value - style.min) / (style.max - style.min)).clamp(0.0, 1.0);
            let want = match colour {
                Some(gradient) => gradient.eval_continuous(t).into_array(),
                None => [(t * 255.0).round() as u8; 3],
            };
            assert_eq!(drawn, [want[0], want[1], want[2], 255], "value {value}");
        }
    }
}

#[tokio::test]
async fn rgb_image_keeps_its_colours() {
    // One copy with its no-data value, and one where conversion adds an alpha band.
    let with_nodata = changed("satellite-rgb-uint8.tif", "gdal_translate", &[], HAS_NODATA);
    let with_alpha = changed(
        "satellite-rgb-uint8.tif",
        "gdal_translate",
        &["-a_nodata", "none"],
        WHOLE,
    );

    for (_dir, _, file) in [with_nodata, with_alpha] {
        let cog = open(&file).await;
        let level = cog.levels()[0];
        let reference = Reference::read(&file, 0, level.width, level.height);
        let (pixels, _) = first_tile(&cog, &style(Ramp::Viridis)).await;
        let (x, y) = tiles_over(&level)[0];
        let window = tile_window(level.zoom, x, y, &level).unwrap();
        let mut drawn = 0;
        for (index, got) in pixels.chunks(4).enumerate() {
            let col = window.x0 as i64 + (index % 256) as i64;
            let row = window.y0 as i64 + (index / 256) as i64;
            if got[3] == 0 || col < 0 || row < 0 {
                continue;
            }
            let want = [0, 1, 2].map(|band| reference.at(band, col as usize, row as usize) as u8);
            assert_eq!(got[..3], want, "at {col},{row}");
            drawn += 1;
        }
        assert!(drawn > 1000);
    }
}

#[tokio::test]
async fn class_colours_are_used() {
    let (_dir, file) = ready("landcover-classes-uint8.tif", HAS_NODATA);
    let cog = open(&file).await;
    // The colour table as GDAL reports it, such as "  10: 0,100,0,255".
    let info = gdal("gdalinfo", &[path(&file)]);
    let table: std::collections::HashMap<u8, [u8; 3]> = info
        .lines()
        .filter_map(|line| {
            let (index, colour) = line.trim().split_once(": ")?;
            let mut parts = colour.split(',').map(|p| p.parse::<u8>().ok());
            let colour = [parts.next()??, parts.next()??, parts.next()??];
            Some((index.parse().ok()?, colour))
        })
        .collect();

    let (pixels, window) = first_tile(&cog, &style(Ramp::Viridis)).await;

    let mut drawn = 0;
    for (index, got) in pixels.chunks(4).enumerate() {
        if window.alpha()[index] == 0 {
            continue;
        }
        let class = window.values()[index] as u8;
        assert_eq!(got[..3], table[&class], "class {class}");
        drawn += 1;
    }
    assert!(drawn > 1000);
}

const SHORT_TEXTS: &[&str] = &[
    "-mo",
    "UNITS=°C über Null",
    "-mo",
    "TIFFTAG_ARTIST=Zoë",
    "-mo",
    "TIFFTAG_COPYRIGHT=©",
    "-mo",
    "TIFFTAG_IMAGEDESCRIPTION=Höhe",
];

#[tokio::test]
async fn text_outside_ascii_in_the_source_does_not_stop_the_map() {
    let (_dir, _, file) = changed("elevation-float32.tif", "gdal_translate", SHORT_TEXTS, DECIMAL);

    let cog = open(&file).await;

    assert_eq!(cog.levels()[0].width % 256, 0);
}

#[tokio::test]
async fn a_header_the_reader_cannot_take_is_an_error_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("raster.tif");
    let original = data("elevation-float32.tif");
    // Converted without emptying the text tags, so the reader meets one it cannot take.
    gdal(
        "gdal_translate",
        &[
            "-q",
            "-of",
            "COG",
            "-co",
            "BIGTIFF=YES",
            "-mo",
            "TIFFTAG_ARTIST=Zoë",
            path(&original),
            path(&file),
        ],
    );
    let store = std::sync::Arc::new(object_store::local::LocalFileSystem::new_with_prefix(dir.path()).unwrap());

    let result = Cog::open(store, "raster.tif".into()).await;

    assert!(matches!(result, Err(RasterError::Unsupported(_))), "{result:?}");
}

#[tokio::test]
async fn memory_use_grows_with_the_number_of_blocks() {
    let (_small_dir, small) = ready("satellite-red-uint16.tif", HAS_NODATA);
    let (_large_dir, _, large) = changed(
        "satellite-red-uint16.tif",
        "gdal_translate",
        &["-outsize", "400%", "400%"],
        HAS_NODATA,
    );

    let (small, large) = (open(&small).await.memory_bytes(), open(&large).await.memory_bytes());

    // Where each block starts and how long it is, 8 bytes each.
    assert!(small >= 5 * 16, "{small}");
    assert!(large >= small + 60 * 16, "{small} {large}");
}

#[tokio::test]
async fn each_overview_of_a_thin_raster_is_one_zoom_further_out() {
    let (_dir, _, file) = changed(
        "satellite-red-uint16.tif",
        "gdal_translate",
        &[
            "-outsize",
            "100",
            "100000",
            "-a_ullr",
            "1700000",
            "7200000",
            "1701000",
            "6200000",
            "-a_srs",
            "EPSG:3857",
        ],
        HAS_NODATA,
    );

    let cog = open(&file).await;

    let zooms: Vec<u8> = cog.levels().iter().map(|level| level.zoom).collect();
    let expected: Vec<u8> = (0..zooms.len() as u8).map(|i| zooms[0] - i).collect();
    assert_eq!(zooms, expected);
}

#[tokio::test]
async fn a_source_that_brings_its_own_overviews_gets_regular_ones() {
    // Already on the map grid, with every second overview, which conversion would otherwise keep.
    let (_dir, first) = ready("satellite-red-uint16.tif", HAS_NODATA);
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.tif");
    let file = dir.path().join("raster.tif");
    gdal(
        "gdal_translate",
        &[
            "-q",
            "-outsize",
            "400%",
            "400%",
            "-co",
            "TILED=YES",
            path(&first),
            path(&source),
        ],
    );
    gdal("gdaladdo", &["-q", path(&source), "4"]);
    convert(&source, &file, HAS_NODATA);

    let cog = open(&file).await;

    let zooms: Vec<u8> = cog.levels().iter().map(|level| level.zoom).collect();
    let expected: Vec<u8> = (0..zooms.len() as u8).map(|i| zooms[0] - i).collect();
    assert_eq!(zooms, expected);
    assert!(zooms.len() > 2);
}

#[tokio::test]
async fn overviews_that_skip_a_zoom_are_refused_not_misplaced() {
    let (_dir, first) = ready("satellite-red-uint16.tif", HAS_NODATA);
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.tif");
    gdal(
        "gdal_translate",
        &[
            "-q",
            "-outsize",
            "400%",
            "400%",
            "-co",
            "TILED=YES",
            path(&first),
            path(&source),
        ],
    );
    gdal("gdaladdo", &["-q", path(&source), "4"]);
    let store = std::sync::Arc::new(object_store::local::LocalFileSystem::new_with_prefix(dir.path()).unwrap());

    let result = Cog::open(store, "source.tif".into()).await;

    assert!(matches!(result, Err(RasterError::Unsupported(_))), "{result:?}");
}

#[tokio::test]
async fn memory_use_counts_the_text_in_the_header() {
    let text = format!("NOTES={}", "a".repeat(100_000));
    let (_dir, _, file) = changed(
        "satellite-red-uint16.tif",
        "gdal_translate",
        &["-mo", &text],
        HAS_NODATA,
    );

    assert!(open(&file).await.memory_bytes() >= 100_000);
}

#[tokio::test]
async fn a_file_that_is_not_on_the_map_grid_is_refused() {
    let store = std::sync::Arc::new(object_store::local::LocalFileSystem::new_with_prefix(data("")).unwrap());

    for name in ["satellite-red-uint16.tif", "europe.gpkg", "no-such-file.tif"] {
        assert!(Cog::open(store.clone(), name.into()).await.is_err(), "{name}");
    }
}
