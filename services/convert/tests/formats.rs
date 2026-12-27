mod support;

use std::fs::{self, File};
use std::io::Write;
use std::process::Command;
use std::sync::Arc;

use arrow_array::{ArrayRef, BinaryArray, Int32Array, ListArray, RecordBatch, types::Int32Type};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use serde_json::{Value, json};
use support::{Attempt, Converter, assert_close, data, fixture, layers_in_first_tile, run};

/// The shapes that went into the tiles, counted before tippecanoe thins them.
fn layers(attempt: &Attempt) -> Vec<(String, String, i64)> {
    let meta = attempt.meta();
    let describe = |layer: &Value| {
        let text = |name: &str| layer[name].as_str().unwrap().to_owned();
        (
            text("name"),
            text("geometry"),
            layer["source"]["rows"].as_i64().unwrap(),
        )
    };
    meta["layers"].as_array().unwrap().iter().map(describe).collect()
}

fn layer(name: &str, geometry: &str, rows: i64) -> (String, String, i64) {
    (name.to_owned(), geometry.to_owned(), rows)
}

fn first_tile(attempt: &Attempt) -> Vec<(String, Vec<Value>)> {
    attempt.meta();
    layers_in_first_tile(&attempt.output("vector.pmtiles"))
}

#[test]
fn each_format_becomes_a_map() {
    let converter = Converter::start();
    for (file, name, geometry, rows) in [
        ("countries.shp.zip", "ne_110m_admin_0_countries", "polygon", 177),
        ("rivers.geojson", "ne_110m_rivers_lake_centerlines", "line", 13),
        ("places.parquet", "source", "point", 243),
        ("weather-stations.csv", "source", "point", 238),
    ] {
        let attempt = converter.convert(&data(file));
        assert_eq!(layers(&attempt), [layer(name, geometry, rows)], "{file}");
        assert_eq!(attempt.meta()["layers"][0]["source"]["crs"], "EPSG:4326", "{file}");
        assert!(!first_tile(&attempt)[0].1.is_empty(), "{file}");
    }
}

#[test]
fn a_zip_with_two_shapefiles_gives_two_layers() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("two.shp.zip"));
    assert_eq!(
        layers(&attempt),
        [
            layer("first/countries", "polygon", 177),
            layer("second/countries", "polygon", 177)
        ]
    );
}

#[test]
fn latin_1_text_with_a_cpg_file_is_read_correctly() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("latin.shp.zip"));
    assert_eq!(first_tile(&attempt)[0].1[0]["properties"]["city"], "Zürich");
}

#[test]
fn a_zip_that_cannot_be_shown_is_refused() {
    let converter = Converter::start();
    let none = "This archive holds no shapefile";
    let damaged = "This file is damaged or is not a zipped Shapefile";
    converter.refuses(&[
        (fixture("no-shapefile.zip"), none),
        (fixture("nested.shp.zip"), none),
        (fixture("escaping.shp.zip"), none),
        (fixture("no-prj.shp.zip"), "This file has no coordinate system"),
        (fixture("truncated.zip"), damaged),
        (fixture("renamed.zip"), damaged),
        (fixture("many.shp.zip"), "This archive holds more than 100 shapefiles"),
    ]);
}

#[test]
fn a_zip_that_grows_without_end_stops_at_the_limits_of_the_job() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("bomb.shp.zip"));
    // It asks for far less than the archive unpacks to.
    assert!(attempt.json("size.json")["bytes"].as_u64().unwrap() < 300_000_000);
    let refused = "This file needs far more disk space than its size suggests";
    assert_eq!(attempt.result(), json!({"ok": false, "reason": refused}));
}

#[test]
fn geojson_keeps_lists_and_drops_empty_shapes() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("mixed.geojson"));
    let meta = attempt.meta();
    assert_eq!(meta["layers"][0]["source"]["rows"], 4);
    let tile = first_tile(&attempt);
    assert_eq!(tile[0].1.len(), 1);
    let properties = &tile[0].1[0]["properties"];
    assert_eq!(properties["at"], "12:00:00");
    assert!(properties["tags"].as_str().unwrap().contains('b'), "{properties}");
}

#[test]
fn csv_rows_without_usable_coordinates_are_left_out_and_counted() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("semicolons.csv"));
    let meta = attempt.meta();
    let layer = &meta["layers"][0];
    assert_eq!(layer["source"]["rows"], 6);
    assert_eq!(layer["skipped"], 4);
    assert_close(&meta["bounds"], &[15.44, 47.07, 16.37, 48.21], 0.001);
    // A code keeps its zeros.
    assert_eq!(layer["fields"][3], json!({"name": "code", "type": "string"}));
    let tile = first_tile(&attempt);
    assert!(tile[0].1.iter().any(|shape| shape["properties"]["code"] == "010"));
}

#[test]
fn csv_columns_are_found_whatever_separates_them() {
    let converter = Converter::start();
    for file in ["tabs.csv", "bom.csv"] {
        let meta = converter.convert(&fixture(file)).meta();
        assert_close(&meta["bounds"], &[15.0, 48.0, 15.0, 48.0], 0.001);
        assert_eq!(meta["layers"][0]["skipped"], 0, "{file}");
    }
}

#[test]
fn csv_types_hold_for_every_row() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("types.csv")).meta();
    let columns = &meta["layers"][0]["source"]["columns"];
    assert_eq!(columns[2], json!({"name": "whole", "type": "Integer64"}));
    assert_eq!(columns[3], json!({"name": "decimal", "type": "Real"}));
    // The last row of thousands is text, so nothing in the column is lost.
    assert_eq!(columns[4], json!({"name": "late", "type": "String"}));
}

#[test]
fn files_of_the_new_formats_that_cannot_be_read_are_refused() {
    let converter = Converter::start();
    converter.refuses(&[
        (
            fixture("truncated.geojson"),
            "This file is damaged or is not a GeoJSON file",
        ),
        (
            fixture("renamed.geojson"),
            "This file is damaged or is not a GeoJSON file",
        ),
        (fixture("truncated.csv"), "This file is damaged or is not a CSV file"),
        (fixture("renamed.csv"), "This file is damaged or is not a CSV file"),
        (
            fixture("latin-1.csv"),
            "This file is not valid text (UTF-8). Save it as UTF-8 and upload it again",
        ),
        (
            fixture("no-columns.csv"),
            "This file has no coordinate columns. Name them longitude and latitude",
        ),
        (fixture("no-coordinates.csv"), "This file has nothing to show on a map"),
        (
            fixture("truncated.parquet"),
            "This file is damaged or is not a GeoParquet file",
        ),
        (
            fixture("renamed.parquet"),
            "This file is damaged or is not a GeoParquet file",
        ),
    ]);
}

/// A GeoParquet file with one point for each of two rows.
fn parquet(name: &str, geo: Option<Value>) -> std::path::PathBuf {
    let point = |x: f64, y: f64| {
        let mut wkb = vec![1, 1, 0, 0, 0];
        wkb.extend(x.to_le_bytes());
        wkb.extend(y.to_le_bytes());
        wkb
    };
    let points = [point(500_000.0, 5_300_000.0), point(500_100.0, 5_300_100.0)];
    let shapes: ArrayRef = Arc::new(BinaryArray::from_iter_values(&points));
    let columns: [(&str, ArrayRef); 4] = [
        ("shape", shapes.clone()),
        ("count", Arc::new(Int32Array::from(vec![Some(1), None]))),
        ("photo", Arc::new(BinaryArray::from_iter_values([b"x", b"y"]))),
        (
            "list",
            Arc::new(ListArray::from_iter_primitive::<Int32Type, _, _>([
                Some(vec![Some(1), Some(2)]),
                None,
            ])),
        ),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let metadata = geo.map(|geo| vec![KeyValue::new("geo".to_owned(), geo.to_string())]);
    let settings = WriterProperties::builder().set_key_value_metadata(metadata).build();
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("parquet");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    let mut writer = ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), Some(settings)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    path
}

fn geo(column: Value) -> Value {
    json!({"version": "1.1.0", "primary_column": "shape", "columns": {"shape": column}})
}

#[test]
fn geoparquet_in_another_system_is_moved_to_the_web_map() {
    let converter = Converter::start();
    let utm = json!({"type": "ProjectedCRS", "name": "WGS 84 / UTM zone 33N",
        "base_crs": {"name": "WGS 84", "datum": {"type": "GeodeticReferenceFrame", "name": "World Geodetic System 1984",
            "ellipsoid": {"name": "WGS 84", "semi_major_axis": 6378137, "inverse_flattening": 298.257223563}},
            "coordinate_system": {"subtype": "ellipsoidal", "axis": [
                {"name": "Geodetic latitude", "abbreviation": "Lat", "direction": "north", "unit": "degree"},
                {"name": "Geodetic longitude", "abbreviation": "Lon", "direction": "east", "unit": "degree"}]}},
        "conversion": {"name": "UTM zone 33N", "method": {"name": "Transverse Mercator", "id": {"authority": "EPSG", "code": 9807}},
            "parameters": [
                {"name": "Latitude of natural origin", "value": 0, "unit": "degree"},
                {"name": "Longitude of natural origin", "value": 15, "unit": "degree"},
                {"name": "Scale factor at natural origin", "value": 0.9996, "unit": "unity"},
                {"name": "False easting", "value": 500000, "unit": "metre"},
                {"name": "False northing", "value": 0, "unit": "metre"}]},
        "coordinate_system": {"subtype": "Cartesian", "axis": [
            {"name": "Easting", "abbreviation": "E", "direction": "east", "unit": "metre"},
            {"name": "Northing", "abbreviation": "N", "direction": "north", "unit": "metre"}]},
        "id": {"authority": "EPSG", "code": 32633}});
    let file = parquet("utm.parquet", Some(geo(json!({"encoding": "WKB", "crs": utm}))));
    let attempt = converter.convert(&file);
    let meta = attempt.meta();
    assert_close(&meta["bounds"], &[15.0, 47.85, 15.0013, 47.8509], 0.01);
    let layer = &meta["layers"][0];
    assert_eq!(layer["source"]["crs"], "EPSG:32633");
    assert_eq!(layer["source"]["rows"], 2);
    assert_eq!(
        layer["source"]["columns"],
        json!([{"name": "count", "type": "Integer"}, {"name": "photo", "type": "Binary"},
               {"name": "list", "type": "String"}])
    );
    assert_eq!(
        layer["fields"],
        json!([{"name": "count", "type": "number"}, {"name": "list", "type": "string"}])
    );
}

#[test]
fn geoparquet_that_says_too_little_is_refused() {
    let converter = Converter::start();
    let system = "This file has no coordinate system";
    let damaged = "This file is damaged or is not a GeoParquet file";
    converter.refuses(&[
        (parquet("no-geo.parquet", None), damaged),
        (
            parquet("null-crs.parquet", Some(geo(json!({"encoding": "WKB", "crs": null})))),
            system,
        ),
        // Without a system, the coordinates are degrees, which these are not.
        (
            parquet("metres.parquet", Some(geo(json!({"encoding": "WKB"})))),
            "This file has coordinates that are not on the Earth",
        ),
        (
            parquet("points.parquet", Some(geo(json!({"encoding": "point"})))),
            "This GeoParquet file stores shapes in a way that is not supported. Save them as WKB",
        ),
    ]);
}

/// The readers must work on a file far larger than the memory they are given.
#[test]
fn reading_a_table_takes_little_memory() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("memory");
    fs::create_dir_all(&folder).unwrap();
    let mut file = std::io::BufWriter::new(File::create(folder.join("large.csv")).unwrap());
    writeln!(file, "lon,lat,text").unwrap();
    let text = "a".repeat(1000);
    for _ in 0..200_000 {
        writeln!(file, "15,48,{text}").unwrap();
    }
    file.flush().unwrap();
    let script = "ulimit -v 100000 && exec \"$0\" read csv large.csv read.csv";
    let output = run(Command::new("bash")
        .args(["-c", script, env!("CARGO_BIN_EXE_geotrove-convert")])
        .current_dir(&folder));
    assert!(String::from_utf8_lossy(&output.stdout).contains("\"rows\":200000"));
    fs::remove_dir_all(&folder).unwrap();
}
