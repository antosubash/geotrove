mod support;

use std::fs::{self, File};
use std::io::Write;
use std::process::Command;
use std::sync::Arc;

use arrow_array::{
    ArrayRef, BinaryArray, BooleanArray, DictionaryArray, Float64Array, Int32Array, ListArray, RecordBatch,
    StringArray, types::Int32Type,
};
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
fn a_zip_with_backslashes_in_its_names_is_read() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("backslashes.shp.zip"));
    assert_eq!(layers(&attempt), [layer("countries", "polygon", 177)]);
}

#[test]
fn a_zip_that_cannot_be_shown_is_refused() {
    let converter = Converter::start();
    let none = "This archive holds no file that can become a map. Zip a GeoTIFF, NetCDF, GeoPackage or GeoJSON file, or the .shp, .shx, .dbf and .prj files of a shapefile, and upload that";
    let damaged = "This file is damaged or is not a zip archive";
    converter.refuses(&[
        (fixture("no-shapefile.zip"), none),
        (fixture("nested.shp.zip"), none),
        (fixture("escaping.shp.zip"), none),
        (fixture("no-prj.shp.zip"), "This file has no coordinate system"),
        (fixture("truncated.zip"), damaged),
        (fixture("renamed.zip"), damaged),
        (
            fixture("no-encoding.shp.zip"),
            "This file has text that cannot be read. Check that its .cpg file names the right encoding",
        ),
        (
            fixture("cut-utf-8.shp.zip"),
            "This file has text that cannot be read. Check that its .cpg file names the right encoding",
        ),
        (
            fixture("dropped-letters.shp.zip"),
            "This file has text that cannot be read. Check that its .cpg file names the right encoding",
        ),
        (
            fixture("odd-cpg.shp.zip"),
            "This file has text that cannot be read. Check that its .cpg file names the right encoding",
        ),
        (
            fixture("wrong-cpg.shp.zip"),
            "This file has text that cannot be read. Check that its .cpg file names the right encoding",
        ),
        (
            fixture("empty-cpg.shp.zip"),
            "This file has text that cannot be read. Check that its .cpg file names the right encoding",
        ),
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
            fixture("truncated.parquet"),
            "This file is damaged or is not a Parquet file",
        ),
        (
            fixture("renamed.parquet"),
            "This file is damaged or is not a Parquet file",
        ),
    ]);
    refuses_with_columns(
        &converter,
        &fixture("no-columns.csv"),
        "This file has no coordinate columns. Name them longitude and latitude, lon and lat, or x and y",
        &["name", "height"],
    );
    let header = std::fs::read_to_string(fixture("no-coordinates.csv")).unwrap();
    let header: Vec<&str> = header.lines().next().unwrap().split(',').collect();
    refuses_with_columns(
        &converter,
        &fixture("no-coordinates.csv"),
        "No row of this file has coordinates in degrees. Longitude runs from -180 to 180, latitude from -90 to 90",
        &header,
    );
}

/// A refusal that another choice of columns may answer names them.
fn refuses_with_columns(converter: &Converter, file: &std::path::Path, reason: &str, columns: &[&str]) {
    let result = converter.convert(file).result();
    let expected = json!({"ok": false, "reason": reason, "columns": columns});
    assert_eq!(result, expected, "{}", file.display());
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
    written(name, columns, geo)
}

fn written<const N: usize>(name: &str, columns: [(&str, ArrayRef); N], geo: Option<Value>) -> std::path::PathBuf {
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
    converter.refuses(&[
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
    // Without what GeoParquet says, only columns of coordinates can place the rows.
    let columns = ["shape", "count", "photo", "list"];
    refuses_with_columns(
        &converter,
        &parquet("no-geo.parquet", None),
        "This file has no coordinate columns. Name them longitude and latitude, lon and lat, or x and y",
        &columns,
    );
}

#[test]
fn parquet_with_columns_of_coordinates_becomes_points() {
    let converter = Converter::start();
    let columns: [(&str, ArrayRef); 3] = [
        (
            "Longitude",
            Arc::new(Float64Array::from(vec![Some(16.4), Some(200.0), None, Some(15.4)])),
        ),
        (
            "Latitude",
            Arc::new(StringArray::from(vec!["48.2", "48.0", "47.0", "47.1"])),
        ),
        (
            "name",
            Arc::new(StringArray::from(vec!["Wien", "nowhere", "unknown", "Graz"])),
        ),
    ];
    let attempt = converter.convert(&written("plain.parquet", columns, None));
    let meta = attempt.meta();
    let layer = &meta["layers"][0];
    assert_eq!(layer["geometry"], "point");
    assert_eq!(layer["coordinates"], json!(["Longitude", "Latitude"]));
    assert_eq!((&layer["source"]["rows"], &layer["skipped"]), (&json!(4), &json!(2)));
    assert_eq!(layer["source"]["crs"], "EPSG:4326");
    assert_close(&meta["bounds"], &[15.4, 47.1, 16.4, 48.2], 0.001);
    let mut names: Vec<String> = first_tile(&attempt)[0]
        .1
        .iter()
        .map(|feature| feature["properties"]["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Graz", "Wien"]);
}

#[test]
fn coordinates_stored_as_bytes_are_read_as_text_and_yes_or_no_places_nothing() {
    let converter = Converter::start();
    let bytes = |values: [&str; 2]| -> ArrayRef { Arc::new(BinaryArray::from_iter_values(values)) };
    let columns: [(&str, ArrayRef); 2] = [("lon", bytes(["5", "15.4"])), ("lat", bytes(["1", "47.1"]))];
    let attempt = converter.convert(&written("bytes.parquet", columns, None));
    assert_close(&attempt.meta()["bounds"], &[5.0, 1.0, 15.4, 47.1], 0.001);

    let flags = || -> ArrayRef { Arc::new(BooleanArray::from(vec![true, false])) };
    let file = written("flags.parquet", [("lon", flags()), ("lat", flags())], None);
    refuses_with_columns(
        &converter,
        &file,
        "No row of this file has coordinates in degrees. Longitude runs from -180 to 180, latitude from -90 to 90",
        &["lon", "lat"],
    );
}

/// Rows without coordinates are still in the attribute table, however little room they take in the file.
#[test]
fn rows_without_coordinates_count_towards_what_a_file_unpacks_to() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("unplaced");
    fs::create_dir_all(&folder).unwrap();
    let text = "a".repeat(1000);
    let columns: [(&str, ArrayRef); 3] = [
        ("lon", Arc::new(Float64Array::from(vec![None::<f64>; 1000]))),
        ("lat", Arc::new(Float64Array::from(vec![None::<f64>; 1000]))),
        ("text", Arc::new(StringArray::from(vec![text.as_str(); 1000]))),
    ];
    fs::copy(
        written("unplaced.parquet", columns, None),
        folder.join("unplaced.parquet"),
    )
    .unwrap();
    let output = run(Command::new(env!("CARGO_BIN_EXE_geotrove-convert"))
        .args(["read", "parquet-size", "unplaced.parquet"])
        .current_dir(&folder));
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(answer["Ok"]["bytes"].as_u64().unwrap() > 1_000_000, "{answer}");
}

/// The names that the Geo-Wiki validation data use.
#[test]
fn a_csv_file_with_centroid_columns_becomes_points() {
    let converter = Converter::start();
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("centroid");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("centroid.csv");
    fs::write(&file, "rowid,centroid_x,centroid_y\n1,-62.3,-38.6\n2,141.8,-37.6\n").unwrap();
    let attempt = converter.convert(&file);
    let layer = &attempt.meta()["layers"][0];
    assert_eq!(layer["coordinates"], json!(["centroid_x", "centroid_y"]));
    assert_eq!(layer["source"]["rows"], 2);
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

// It runs alone: .config/nextest.toml names it.
#[test]
fn a_table_with_many_short_rows_gets_the_room_it_needs() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("short-rows.csv")).meta();
    assert_eq!(meta["layers"][0]["source"]["rows"], 1_000_000);
}

#[test]
fn odd_column_names_keep_their_columns() {
    let converter = Converter::start();
    for (file, name, value) in [
        ("years.csv", "2020", json!(7)),
        ("separators.csv", "a;b;c;d;e", json!("kept")),
    ] {
        let attempt = converter.convert(&fixture(file));
        let tile = first_tile(&attempt);
        assert!(
            tile[0].1.iter().any(|shape| shape["properties"][name] == value),
            "{file}: {:?}",
            tile[0].1
        );
    }
}

#[test]
fn csv_codes_stay_as_they_are_written() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("codes.csv")).meta();
    let columns: Vec<&str> = meta["layers"][0]["source"]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["type"].as_str().unwrap())
        .collect();
    assert_eq!(columns, ["Integer64", "Integer64", "String", "String", "Real", "Real"]);
}

#[test]
fn the_separator_line_of_excel_is_read() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("excel.csv")).meta();
    assert_eq!(meta["layers"][0]["source"]["rows"], 1);
}

#[test]
fn file_names_in_utf_8_without_the_flag_are_found() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("umlaut.shp.zip"));
    assert_eq!(layers(&attempt), [layer("größe", "point", 1)]);
}

/// A GeoParquet file of one point, repeated, with columns that hold one long text over and over.
/// It is small, because Parquet writes a repeated text once.
fn repeating(name: &str, rows: usize, columns: usize) -> std::path::PathBuf {
    let mut point = vec![1, 1, 0, 0, 0];
    point.extend(15.0_f64.to_le_bytes());
    point.extend(48.0_f64.to_le_bytes());
    let shapes: ArrayRef = Arc::new(BinaryArray::from_iter_values(std::iter::repeat_n(&point, rows)));
    let long = "a".repeat(1 << 20);
    let keys = Int32Array::from(vec![0; rows]);
    let text: ArrayRef = Arc::new(DictionaryArray::new(keys, Arc::new(StringArray::from(vec![long]))));
    let mut all = vec![("shape".to_owned(), shapes)];
    all.extend((0..columns).map(|number| (format!("text_{number}"), text.clone())));
    let batch = RecordBatch::try_from_iter(all).unwrap();
    let geo = geo(json!({"encoding": "WKB"}));
    let settings = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new("geo".to_owned(), geo.to_string())]))
        .set_dictionary_page_size_limit(4 << 20)
        .build();
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("parquet");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    let mut writer = ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), Some(settings)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    path
}

#[test]
fn long_values_are_read_a_few_rows_at_a_time() {
    let file = repeating("long.parquet", 1024, 2);
    let folder = file.parent().unwrap();
    let script = "ulimit -v 600000 && exec \"$0\" read parquet long.parquet long.csv";
    let output = run(Command::new("bash")
        .args(["-c", script, env!("CARGO_BIN_EXE_geotrove-convert")])
        .current_dir(folder));
    assert!(String::from_utf8_lossy(&output.stdout).contains("\"rows\":1024"));
    fs::remove_file(folder.join("long.csv")).unwrap();
}

#[test]
fn a_file_that_takes_too_much_memory_is_refused() {
    let converter = Converter::start();
    converter.refuses(&[(
        repeating("greedy.parquet", 32, 200),
        "This file needs more memory to read than the converter has",
    )]);
}

#[test]
fn a_latin_1_file_whose_cpg_names_its_encoding_is_read() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("named-cpg.shp.zip"));
    assert_eq!(first_tile(&attempt)[0].1[0]["properties"]["city"], "Zürich");
}

#[test]
fn a_wide_table_gets_the_room_it_needs() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("wide.csv")).meta();
    assert_eq!(meta["layers"][0]["source"]["rows"], 4500);
}

#[test]
fn small_and_large_numbers_written_with_an_exponent_are_numbers() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("exponents.csv")).meta();
    let columns = &meta["layers"][0]["source"]["columns"];
    assert_eq!(columns[2]["type"], "Real");
    assert_eq!(columns[3]["type"], "Real");
}

#[test]
fn a_line_break_in_a_column_name_loses_no_column() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("broken-name.csv"));
    let properties = &first_tile(&attempt)[0].1[0]["properties"];
    assert_eq!(properties["Population 2020"], 7, "{properties}");
    assert_eq!(properties["name"], "a");
}

/// Refused soon, although reading all of it would take hours.
#[test]
fn a_small_file_that_holds_terabytes_of_text_is_refused() {
    let converter = Converter::start();
    converter.refuses(&[(
        repeating("endless.parquet", 20_000, 1),
        "This file needs far more disk space than its size suggests",
    )]);
}

#[test]
fn every_encoding_that_gdal_knows_is_read() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("gbk-cpg.shp.zip"));
    assert_eq!(first_tile(&attempt)[0].1[0]["properties"]["city"], "东京");
}

#[test]
fn columns_of_other_names_can_be_chosen() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let csv = folder.path().join("places.csv");
    std::fs::write(&csv, "Ort;Länge;Breite\nWien;16,37;48,21\nGraz;15,44;47,07\n").unwrap();
    let parquet = written(
        "places.parquet",
        [
            ("east", Arc::new(Float64Array::from(vec![16.37])) as ArrayRef),
            ("north", Arc::new(Float64Array::from(vec![48.21])) as ArrayRef),
        ],
        None,
    );
    let files = [
        (
            csv,
            "source.csv",
            "csv",
            ["Länge", "Breite"],
            json!(["Ort", "Länge", "Breite"]),
            2,
        ),
        (
            parquet,
            "source.parquet",
            "parquet",
            ["east", "north"],
            json!(["east", "north"]),
            1,
        ),
    ];

    for (number, (file, source, format, chosen, columns, rows)) in files.into_iter().enumerate() {
        let order = json!({"kind": "vector", "format": format});
        let attempt = converter.hand_over_all(&format!("{number}-first"), &[(&file, source)], &order);
        attempt.go();
        let result = attempt.result();
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(result["columns"], columns);

        let order = json!({"kind": "vector", "format": format, "coordinates": chosen});
        let attempt = converter.hand_over_all(&format!("{number}-chosen"), &[(&file, source)], &order);
        attempt.go();
        let meta = attempt.meta();
        assert_eq!(meta["layers"][0]["coordinates"], json!(chosen));
        assert_eq!(meta["layers"][0]["source"]["rows"], rows);

        // Columns whose values are no degrees give the choice again.
        let order = json!({"kind": "vector", "format": format, "coordinates": ["gone", chosen[1]]});
        let attempt = converter.hand_over_all(&format!("{number}-gone"), &[(&file, source)], &order);
        attempt.go();
        assert_eq!(attempt.result()["columns"], columns);
    }
}
