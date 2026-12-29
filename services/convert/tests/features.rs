//! The shapes of each layer as FlatGeobuf that can be searched by area, compared with what GDAL finds.

mod support;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

use geotrove_features::{BoundingBox, Features, OnDisk, position_of, rows_in};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use serde_json::{Value, json};
use support::{Attempt, Converter, data, run};

/// A layer's shapes, with the names of its columns, which its attribute table holds.
struct Layer {
    features: Features<OnDisk>,
    names: Vec<String>,
}

/// A feature with its values under their names.
struct Named {
    row: u64,
    geometry: Value,
    properties: Vec<(String, Value)>,
}

impl Named {
    fn get(&self, name: &str) -> &Value {
        let found = self.properties.iter().find(|(given, _)| given == name);
        &found.unwrap_or_else(|| panic!("no {name} in {:?}", self.properties)).1
    }
}

fn open(attempt: &Attempt, layer: usize) -> Layer {
    attempt.meta();
    let table = File::open(attempt.output(&format!("table-{layer}.parquet"))).unwrap();
    let table = ParquetRecordBatchReaderBuilder::try_new(table).unwrap();
    let entries = table.metadata().file_metadata().key_value_metadata().unwrap();
    let geo = entries.iter().find(|entry| entry.key == "geo").unwrap();
    let geo: Value = serde_json::from_str(geo.value.as_ref().unwrap()).unwrap();
    let names = table.schema().fields().iter().map(|field| field.name().clone());
    let names = names.filter(|name| *name != geo["primary_column"]).collect();
    let file = OnDisk::open(attempt.output(&format!("features-{layer}.fgb"))).unwrap();
    Layer {
        features: Features::open(file).unwrap(),
        names,
    }
}

/// All shapes, or those in a box, page by page, in the order of their rows.
fn collect(layer: &mut Layer, area: Option<BoundingBox>, limit: usize) -> Vec<Named> {
    let mut found = Vec::new();
    let mut next = Some(0);
    while let Some(position) = next {
        let page = match area {
            Some(area) => layer.features.in_box(area, position, limit),
            None => layer.features.all(position, limit),
        }
        .unwrap();
        assert!(page.features.len() <= limit);
        assert_eq!(page.too_large, 0);
        found.extend(page.features.into_iter().map(|feature| {
            assert_eq!(feature.values.len(), layer.names.len());
            Named {
                row: feature.row,
                geometry: serde_json::from_str(&feature.geometry).unwrap(),
                properties: layer.names.iter().cloned().zip(feature.values).collect(),
            }
        }));
        next = page.next;
    }
    found.sort_by_key(|feature| feature.row);
    found
}

/// What GDAL reads from a layer, reprojected, and as GeoJSON features.
struct Expected {
    folder: tempfile::TempDir,
}

impl Expected {
    fn of(file: &str, layer: Option<&str>, options: &[&str]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut command = Command::new("ogr2ogr");
        command.args(["-f", "GeoJSON", "-t_srs", "EPSG:4326", "-dim", "XY"]);
        command.args(options).arg(folder.path().join("all.geojson")).arg(file);
        command.args(layer);
        run(&mut command);
        Self { folder }
    }

    fn features(&self, area: Option<BoundingBox>) -> Vec<Value> {
        let all = self.folder.path().join("all.geojson");
        let file = match area {
            None => all,
            Some([west, south, east, north]) => {
                let found = self.folder.path().join("found.geojson");
                _ = fs::remove_file(&found);
                let mut command = Command::new("ogr2ogr");
                command.args(["-f", "GeoJSON", "-spat"]);
                command.args([west, south, east, north].map(|edge| edge.to_string()));
                run(command.arg(&found).arg(all));
                found
            }
        };
        let text: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        text["features"].as_array().unwrap().clone()
    }
}

fn is_close(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Number(one), Value::Number(other)) => (one.as_f64().unwrap() - other.as_f64().unwrap()).abs() < 1e-7,
        (Value::Array(one), Value::Array(other)) => {
            one.len() == other.len() && one.iter().zip(other).all(|(one, other)| is_close(one, other))
        }
        (Value::Object(one), Value::Object(other)) => {
            one.len() == other.len()
                && one
                    .iter()
                    .all(|(key, value)| other.get(key).is_some_and(|other| is_close(value, other)))
        }
        _ => one == other,
    }
}

fn assert_same(found: &[Named], expected: &[Value], what: &str) {
    assert_eq!(found.len(), expected.len(), "{what}");
    for (feature, expected) in found.iter().zip(expected) {
        assert!(
            is_close(&feature.geometry, &expected["geometry"]),
            "{what} row {}: {} {}",
            feature.row,
            feature.geometry,
            expected["geometry"]
        );
        let properties = expected["properties"].as_object().unwrap();
        for (name, value) in properties {
            assert!(
                is_close(feature.get(name), value),
                "{what} row {} {name}: {} {value}",
                feature.row,
                feature.get(name)
            );
        }
        assert_eq!(feature.properties.len(), properties.len(), "{what}");
    }
}

/// Boxes that hold all, a part, hardly anything and nothing of the shapes.
fn boxes(expected: &[Value]) -> Vec<BoundingBox> {
    fn widen(value: &Value, bounds: &mut BoundingBox) {
        match value {
            Value::Array(values) if values.first().is_some_and(Value::is_number) => {
                let (x, y) = (values[0].as_f64().unwrap(), values[1].as_f64().unwrap());
                *bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x), bounds[3].max(y)];
            }
            Value::Array(values) => values.iter().for_each(|value| widen(value, bounds)),
            _ => {}
        }
    }
    let mut bounds = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for feature in expected {
        widen(&feature["geometry"]["coordinates"], &mut bounds);
    }
    // Away from the edges, where the last digits that GDAL writes would decide.
    let [west, south, east, north] = [
        bounds[0] - 0.0001,
        bounds[1] - 0.0001,
        bounds[2] + 0.0001,
        bounds[3] + 0.0001,
    ];
    let (width, height) = (east - west, north - south);
    let part = |x: f64, y: f64, across: f64| {
        let (west, south) = (west + x * width, south + y * height);
        [west, south, west + across * width, south + across * height]
    };
    vec![
        [-180.0, -90.0, 180.0, 90.0],
        part(0.0, 0.0, 0.5),
        part(0.3, 0.4, 0.21),
        part(0.55, 0.55, 0.031),
        part(0.71, 0.13, 0.004),
        [-179.0, -89.0, -178.9, -88.9],
    ]
}

fn assert_matches(attempt: &Attempt, number: usize, file: &str, layer: Option<&str>, options: &[&str]) {
    let expected = Expected::of(file, layer, options);
    let mut layer_read = open(attempt, number);
    let all = expected.features(None);
    assert!(!all.is_empty(), "{file}");
    assert_eq!(layer_read.features.count(), all.len() as u64, "{file}");
    assert_same(&collect(&mut layer_read, None, 17), &all, file);
    for area in boxes(&all) {
        let what = format!("{file} {area:?}");
        assert_same(
            &collect(&mut layer_read, Some(area), 1000),
            &expected.features(Some(area)),
            &what,
        );
        assert_same(
            &collect(&mut layer_read, Some(area), 3),
            &expected.features(Some(area)),
            &what,
        );
    }
}

#[test]
fn each_layer_of_a_geopackage_is_searched_in_degrees() {
    let converter = Converter::start();
    let attempt = converter.convert(&data("europe.gpkg"));
    let layers = attempt.meta()["layers"].as_array().unwrap().clone();
    assert_eq!(layers.len(), 2);
    for (number, layer) in layers.iter().enumerate() {
        let name = layer["name"].as_str().unwrap();
        assert_matches(&attempt, number, data("europe.gpkg").to_str().unwrap(), Some(name), &[]);
    }
}

#[test]
fn a_zipped_shapefile_geojson_and_csv_are_searched() {
    let converter = Converter::start();
    let inside = format!(
        "/vsizip/{}/ne_110m_admin_0_countries.shp",
        data("countries.shp.zip").display()
    );
    assert_matches(&converter.convert(&data("countries.shp.zip")), 0, &inside, None, &[]);
    let rivers = data("rivers.geojson");
    assert_matches(&converter.convert(&rivers), 0, rivers.to_str().unwrap(), None, &[]);
    let stations = data("weather-stations.csv");
    // Said here column by column, because GDAL versions guess differently about numbers with a plus sign, and newer
    // ones find no point in coordinates with one.
    let points = "SELECT CAST(USAF AS INTEGER) AS USAF, CAST(WBAN AS INTEGER) AS WBAN, \"STATION NAME\", CTRY, STATE, \
                  ICAO, CAST(LAT AS REAL) AS LAT, CAST(LON AS REAL) AS LON, CAST(\"ELEV(M)\" AS REAL) AS \"ELEV(M)\", \
                  CAST(\"BEGIN\" AS INTEGER) AS \"BEGIN\", CAST(\"END\" AS INTEGER) AS \"END\", \
                  MakePoint(CAST(LON AS REAL), CAST(LAT AS REAL), 4326) AS geometry FROM \"weather-stations\"";
    let options = ["-oo", "EMPTY_STRING_AS_NULL=YES", "-dialect", "SQLite", "-sql", points];
    assert_matches(
        &converter.convert(&stations),
        0,
        stations.to_str().unwrap(),
        None,
        &options,
    );
}

#[test]
fn a_geoparquet_file_holds_every_row_and_can_be_looked_up_by_row() {
    let converter = Converter::start();
    let attempt = converter.convert(&data("places.parquet"));
    let mut features = open(&attempt, 0);
    let all = collect(&mut features, None, 100);
    assert_eq!(all.len(), 243);
    assert_eq!(
        all.iter().map(|feature| feature.row).collect::<Vec<_>>(),
        (1..=243).collect::<Vec<_>>()
    );
    let list = OnDisk::open(attempt.output("features-0.rows")).unwrap();
    assert_eq!(rows_in(&list), 243);
    for feature in &all {
        let position = position_of(&list, feature.row).unwrap().unwrap();
        let found = features.features.at(position).unwrap().unwrap();
        assert_eq!(found.row, feature.row);
        assert_eq!(
            serde_json::from_str::<Value>(&found.geometry).unwrap(),
            feature.geometry
        );
    }
    assert_eq!(position_of(&list, 0).unwrap(), None);
    assert_eq!(position_of(&list, 244).unwrap(), None);
}

fn made(folder: &Path, name: &str, text: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn rows_without_a_shape_are_left_out_and_several_parts_stay_one_feature() {
    let folder = tempfile::tempdir().unwrap();
    let point = |x: f64| json!({"type": "Point", "coordinates": [x, 1.0]});
    let parts = json!({"type": "MultiPoint", "coordinates": [[1.0, 1.0], [30.0, 1.0]]});
    let geometries = [point(5.0), Value::Null, parts.clone(), Value::Null, point(40.0)];
    let features: Vec<Value> = geometries
        .iter()
        .enumerate()
        .map(|(number, geometry)| json!({"type": "Feature", "properties": {"n": number}, "geometry": geometry}))
        .collect();
    let file = made(
        folder.path(),
        "gaps.geojson",
        &json!({"type": "FeatureCollection", "features": features}).to_string(),
    );
    let csv = made(
        folder.path(),
        "gaps.csv",
        "name,lon,lat\na,5,1\nb,,\nc,7,1\nd,200,1\ne,9,1\n",
    );

    let converter = Converter::start();
    for (file, rows, several) in [(file, vec![1, 3, 5], true), (csv, vec![1, 3, 5], false)] {
        let attempt = converter.convert(&file);
        let mut features = open(&attempt, 0);
        let all = collect(&mut features, None, 10);
        assert_eq!(all.iter().map(|feature| feature.row).collect::<Vec<_>>(), rows);
        assert_eq!(rows_in(&OnDisk::open(attempt.output("features-0.rows")).unwrap()), 5);
        if several {
            assert!(is_close(&all[1].geometry, &parts), "{}", all[1].geometry);
            assert_eq!(all[1].get("n"), &json!(2));
            // Both ends of it, and the box around it that no part is in.
            assert_eq!(collect(&mut features, Some([29.0, 0.0, 31.0, 2.0]), 10).len(), 1);
            assert!(collect(&mut features, Some([10.0, 0.0, 20.0, 2.0]), 10).is_empty());
        }
    }
}

#[test]
fn a_box_across_longitude_180_has_a_part_at_each_end() {
    let folder = tempfile::tempdir().unwrap();
    let file = made(
        folder.path(),
        "ends.csv",
        "name,lon,lat\nwest,-179,0\nmiddle,0,0\neast,179,0\n",
    );
    let converter = Converter::start();
    let mut features = open(&converter.convert(&file), 0);
    let found = collect(&mut features, Some([170.0, -1.0, -170.0, 1.0]), 10);
    let names: Vec<&Value> = found.iter().map(|feature| feature.get("name")).collect();
    assert_eq!(names, ["west", "east"]);
}

#[test]
fn every_column_keeps_its_values_whatever_it_is_called() {
    let folder = tempfile::tempdir().unwrap();
    let feature = |small: i64, large: i64| {
        let properties = json!({"Name": "A", "name": "b", "NAME": "c", "_rowid_": "r", "c0": "d", "f": 0.1,
                                "small": small, "large": large, "yes": true});
        json!({"type": "Feature", "properties": properties, "geometry": {"type": "Point", "coordinates": [1, 2]}})
    };
    // The later row has numbers that a column typed by its first row would cut short.
    let features = json!({"type": "FeatureCollection", "features": [feature(1, 2), feature(70_000, 5_000_000_000)]});
    let file = made(folder.path(), "names.geojson", &features.to_string());
    let converter = Converter::start();
    let mut layer = open(&converter.convert(&file), 0);
    let all = collect(&mut layer, None, 10);
    // Their order is that of the attribute table, which depends on how the reader of JSON was built.
    let expected = json!({"NAME": "c", "Name": "A", "_rowid_": "r", "c0": "d", "f": 0.1,
                          "large": 5_000_000_000_i64, "name": "b", "small": 70_000, "yes": true});
    let mut names = layer.names.clone();
    names.sort();
    assert_eq!(
        names,
        expected
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    );
    for (name, value) in expected.as_object().unwrap() {
        assert_eq!(all[1].get(name), value, "{name}");
    }
}

#[test]
fn a_table_with_as_many_columns_as_allowed_keeps_the_last() {
    let folder = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..1997).map(|number| format!("v{number}")).collect();
    let header = format!("lon,lat,{}\n", names.join(","));
    let row = format!("1,2,{}\n", names.join(","));
    let file = made(folder.path(), "wide.csv", &(header + &row));
    let converter = Converter::start();
    let all = collect(&mut open(&converter.convert(&file), 0), None, 10);
    assert_eq!(all[0].get("v1996"), &json!("v1996"));
}

#[test]
fn a_layer_of_the_widest_table_is_indexed() {
    let folder = tempfile::tempdir().unwrap();
    let properties: serde_json::Map<String, Value> =
        (0..1998).map(|number| (format!("v{number}"), json!(number))).collect();
    let point = json!({"type": "Point", "coordinates": [1, 2]});
    let feature = json!({"type": "Feature", "properties": properties, "geometry": point});
    let wide = json!({"type": "FeatureCollection", "features": [feature]});
    let wide = made(folder.path(), "wide.geojson", &wide.to_string());

    let converter = Converter::start();
    let all = collect(&mut open(&converter.convert(&wide), 0), None, 10);
    assert_eq!(all[0].get("v1997"), &json!(1997));
}

#[test]
fn longitudes_past_180_are_found_where_the_map_draws_them() {
    let folder = tempfile::tempdir().unwrap();
    let point = |x: f64| {
        json!({"type": "Feature", "properties": {},
                               "geometry": {"type": "Point", "coordinates": [x, 0]}})
    };
    let features = json!({"type": "FeatureCollection", "features": [point(10.0), point(190.0)]});
    let file = made(folder.path(), "turned.geojson", &features.to_string());
    let converter = Converter::start();
    let mut layer = open(&converter.convert(&file), 0);
    let found = collect(&mut layer, Some([-175.0, -1.0, -165.0, 1.0]), 10);
    assert_eq!(found.iter().map(|feature| feature.row).collect::<Vec<_>>(), [2]);
}

#[test]
fn a_coordinate_that_is_no_number_leaves_out_its_row_only() {
    let folder = tempfile::tempdir().unwrap();
    let rows = "WKT;n\nPOINT (nan 1);1\nPOINT (5 1);2\n";
    fs::write(folder.path().join("nan.csv"), rows).unwrap();
    let file = folder.path().join("nan.gpkg");
    let mut command = Command::new("ogr2ogr");
    command.arg(&file).arg(folder.path().join("nan.csv"));
    command.args([
        "-a_srs",
        "EPSG:4326",
        "-oo",
        "SEPARATOR=SEMICOLON",
        "-oo",
        "KEEP_GEOM_COLUMNS=NO",
    ]);
    run(&mut command);
    let converter = Converter::start();
    let all = collect(&mut open(&converter.convert(&file), 0), None, 10);
    assert_eq!(all.iter().map(|feature| feature.row).collect::<Vec<_>>(), [2]);
}

/// Whatever the converter may have been made to write, this ends with an answer or an error.
#[test]
fn a_damaged_file_ends_with_an_error() {
    let converter = Converter::start();
    let attempt = converter.convert(&data("rivers.geojson"));
    attempt.meta();
    let original = fs::read(attempt.output("features-0.fgb")).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let try_to_read = |bytes: &[u8]| {
        let path = folder.path().join("damaged.fgb");
        fs::write(&path, bytes).unwrap();
        let mut features = Features::open(OnDisk::open(&path)?)?;
        features.all(0, 1000)?;
        features.in_box([-180.0, -90.0, 180.0, 90.0], 0, 1000)?;
        features.at(3)?;
        Ok::<_, geotrove_features::FeatureError>(())
    };
    for length in [0, 3, 11, 12, 40, 300, original.len() / 2, original.len() - 1] {
        assert!(try_to_read(&original[..length]).is_err(), "cut to {length}");
    }
    // A header, index entry or length that names far more than there is.
    for start in (8..original.len().min(1200)).step_by(3) {
        for value in [0xff, 0x7f] {
            let mut damaged = original.clone();
            damaged[start..(start + 4).min(original.len())].fill(value);
            _ = try_to_read(&damaged);
        }
    }
}
