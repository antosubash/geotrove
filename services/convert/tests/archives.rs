//! Zip archives that hold something else than shapefiles.

mod support;

use support::{Converter, assert_close, data, fixture};

const TOO_MANY: &str = "This archive holds more than one file that can become a map. Zip one file, with the files that belong to it, and upload that";
const DAMAGED: &str = "This file is damaged or is not a zip archive";

#[test]
fn a_geotiff_is_read_with_the_files_that_belong_to_it() {
    let converter = Converter::start();
    let direct = converter.convert(&data("landcover-classes-uint8.tif")).meta();
    let meta = converter.convert(&fixture("raster.zip")).meta();

    assert_eq!(meta["kind"], "raster");
    // A world file holds rounded numbers.
    assert_close(&meta["bounds"], &[15.57, 48.39, 15.63, 48.43], 1e-6);
    for fact in ["min", "max", "minzoom", "maxzoom", "dtype"] {
        assert_eq!(meta[fact], direct[fact], "{fact}");
    }
    assert_eq!(meta["source"]["crs"], direct["source"]["crs"]);
    assert_eq!(meta["source"]["width"], direct["source"]["width"]);
}

#[test]
fn other_kinds_of_map_are_found_too() {
    let converter = Converter::start();
    for (file, kind, output) in [
        ("netcdf.zip", "raster", "raster-0-0.tif"),
        ("geopackage.zip", "vector", "vector.pmtiles"),
        ("geojson.zip", "vector", "vector.pmtiles"),
    ] {
        let attempt = converter.convert(&fixture(file));
        assert_eq!(attempt.meta()["kind"], kind, "{file}");
        assert!(std::path::Path::new(&attempt.output(output)).exists(), "{file}");
    }
}

/// A shapefile archive says nothing about its kind, as before.
#[test]
fn a_zipped_shapefile_stays_a_vector_file() {
    let converter = Converter::start();
    let meta = converter.convert(&data("countries.shp.zip")).meta();
    assert_eq!(meta["kind"], serde_json::Value::Null);
}

#[test]
fn nothing_is_unpacked_before_there_is_room() {
    let converter = Converter::start();
    let attempt = converter.submit(&fixture("raster.zip"));

    let needed = attempt.json("unpack.json");
    assert!(needed["bytes"].as_u64().unwrap() > 300_000, "{needed}");
    assert!(!attempt.has("work/unpacked") && !attempt.has("unpacked") && !attempt.has("size.json"));
    attempt.go();
    assert_eq!(attempt.result()["ok"], true);
}

#[test]
fn an_archive_that_cannot_be_unpacked_is_refused() {
    let converter = Converter::start();
    converter.refuses(&[
        (fixture("two-maps.zip"), TOO_MANY),
        (
            fixture("claims-too-much.zip"),
            "This archive unpacks to far more than its size suggests",
        ),
        (fixture("claims-too-little.zip"), DAMAGED),
    ]);
}

#[test]
fn an_empty_file_in_an_archive_is_refused() {
    let converter = Converter::start();
    converter.refuses(&[
        (fixture("empty-tif.zip"), "This file is damaged or is not a GeoTIFF"),
        (
            fixture("empty-geojson.zip"),
            "This file is damaged or is not a GeoJSON file",
        ),
    ]);
}

#[test]
fn a_world_file_with_a_long_ending_is_read() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("long-ending.zip")).meta();
    assert_close(&meta["bounds"], &[15.57, 48.39, 15.63, 48.43], 1e-6);
}
