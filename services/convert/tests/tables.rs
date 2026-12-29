//! The attribute table of each layer of a map, as GeoParquet.

mod support;

use std::fs::{self, File};
use std::io::Write;
use std::process::Command;
use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::{Array, ArrayRef, BinaryArray, RecordBatch, StringArray, UInt64Array};
use arrow_cast::cast;
use arrow_cast::display::{ArrayFormatter, FormatOptions};
use arrow_schema::DataType;
use geozero::ToJson;
use geozero::wkb::Wkb;
use parquet::arrow::ArrowWriter;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use serde_json::{Value, json};
use support::{Attempt, Converter, data, fixture, run};

struct Table {
    geo: Value,
    columns: Vec<(String, DataType)>,
    rows: RecordBatch,
}

impl Table {
    fn read(attempt: &Attempt, layer: usize) -> Self {
        attempt.meta();
        let file = File::open(attempt.output(&format!("table-{layer}.parquet"))).unwrap();
        let builder = ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
        let entries = builder.metadata().file_metadata().key_value_metadata().unwrap();
        let geo = entries.iter().find(|entry| entry.key == "geo").unwrap();
        let geo = serde_json::from_str(geo.value.as_ref().unwrap()).unwrap();
        let schema = builder.schema().clone();
        let columns = schema
            .fields()
            .iter()
            .map(|field| (field.name().clone(), field.data_type().clone()))
            .collect();
        let batches: Vec<RecordBatch> = builder.build().unwrap().map(Result::unwrap).collect();
        let rows = arrow_select::concat::concat_batches(&schema, &batches).unwrap();
        Self { geo, columns, rows }
    }

    fn column(&self, name: &str) -> &ArrayRef {
        self.rows
            .column_by_name(name)
            .unwrap_or_else(|| panic!("no column {name}"))
    }

    fn texts(&self, name: &str) -> Vec<Option<String>> {
        let column = self.column(name);
        let settings = FormatOptions::default();
        let text = ArrayFormatter::try_new(column.as_ref(), &settings).unwrap();
        (0..column.len())
            .map(|row| (!column.is_null(row)).then(|| text.value(row).to_string()))
            .collect()
    }

    fn shape_column(&self) -> &str {
        self.geo["primary_column"].as_str().unwrap()
    }

    /// Each shape as WKB.
    fn shapes(&self) -> Vec<Option<Vec<u8>>> {
        let column = self.column(self.shape_column()).as_binary::<i32>();
        column.iter().map(|shape| shape.map(<[u8]>::to_vec)).collect()
    }
}

/// What `ogrinfo` reads from one layer of the source.
fn source(file: &str, layer: Option<&str>) -> (Value, Vec<Value>) {
    let mut command = Command::new("ogrinfo");
    command.args(["-json", "-features", "-oo", "ARRAY_AS_STRING=YES", file]);
    command.args(layer);
    let mut answer: Value = serde_json::from_slice(&run(&mut command).stdout).unwrap();
    let mut layer = answer["layers"][0].take();
    let features = serde_json::from_value(layer["features"].take()).unwrap();
    (layer, features)
}

/// The names, types, values and shapes of a table are those of the source.
fn assert_matches(table: &Table, file: &str, layer: Option<&str>) {
    let (about, features) = source(file, layer);
    assert_eq!(table.rows.num_rows(), features.len(), "{file}");
    let fields = about["fields"].as_array().unwrap();
    let names: Vec<&str> = fields.iter().map(|field| field["name"].as_str().unwrap()).collect();
    let columns: Vec<&str> = table.columns.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(columns[..names.len()], names, "{file}");
    assert_eq!(columns[names.len()..], [table.shape_column()], "{file}");

    for (field, (name, kind)) in fields.iter().zip(&table.columns) {
        let expected = match field["type"].as_str().unwrap() {
            "Integer" if field["subType"] == "Boolean" => DataType::Boolean,
            "Integer" if field["subType"] == "Int16" => DataType::Int16,
            "Integer" => DataType::Int32,
            "Integer64" => DataType::Int64,
            "Real" => DataType::Float64,
            "Date" => DataType::Date32,
            "DateTime" => {
                assert!(matches!(kind, DataType::Timestamp(..)), "{name}: {kind}");
                kind.clone()
            }
            _ => DataType::Utf8,
        };
        assert_eq!(*kind, expected, "{file} {name}");
        let texts = table.texts(name);
        for (row, feature) in features.iter().enumerate() {
            let value = &feature["properties"][name];
            let text = texts[row].as_deref();
            let is_same = match (value, text) {
                (Value::Null, None) => true,
                (Value::Number(number), Some(text)) => match kind {
                    DataType::Float64 => text.parse::<f64>().ok() == number.as_f64(),
                    _ => text == number.to_string(),
                },
                (Value::Bool(value), Some(text)) => text == value.to_string(),
                (Value::String(value), Some(text)) => match kind {
                    DataType::Date32 => value.replace('/', "-") == text,
                    DataType::Timestamp(..) => value.replace('/', "-").replacen(' ', "T", 1)[..19] == text[..19],
                    _ => value == text,
                },
                _ => false,
            };
            assert!(is_same, "{file} {name} row {row}: {value} became {text:?}");
        }
    }

    for (row, (shape, feature)) in table.shapes().iter().zip(&features).enumerate() {
        let shape: Value = match shape {
            Some(wkb) => serde_json::from_str(&Wkb(wkb).to_json().unwrap()).unwrap(),
            None => Value::Null,
        };
        assert!(
            is_close(&shape, &feature["geometry"]),
            "{file} row {row}: {shape} {}",
            feature["geometry"]
        );
    }
}

fn is_close(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Number(one), Value::Number(other)) => (one.as_f64().unwrap() - other.as_f64().unwrap()).abs() < 1e-7,
        (Value::Array(one), Value::Array(other)) => {
            one.len() == other.len() && one.iter().zip(other).all(|(one, other)| is_close(one, other))
        }
        (Value::Object(one), Value::Object(other)) => {
            one.len() == other.len() && one.iter().all(|(key, value)| is_close(value, &other[key]))
        }
        _ => one == other,
    }
}

#[test]
fn each_layer_of_a_geopackage_has_its_table() {
    let converter = Converter::start();
    let attempt = converter.convert(&data("europe.gpkg"));
    let layers = attempt.meta()["layers"].as_array().unwrap().clone();
    let file = data("europe.gpkg");
    for (number, layer) in layers.iter().enumerate() {
        let table = Table::read(&attempt, number);
        let name = layer["name"].as_str().unwrap();
        assert_matches(&table, file.to_str().unwrap(), Some(name));
        // In the system of the source, not on the web map.
        assert_eq!(table.geo["version"], "1.1.0");
        assert_eq!(table.geo["columns"][table.shape_column()]["crs"]["id"]["code"], 3035);
    }
    assert_eq!(layers.len(), 2);
}

#[test]
fn a_zipped_shapefile_and_geojson_have_their_tables() {
    let converter = Converter::start();
    for (name, inside) in [
        ("countries.shp.zip", "/vsizip/{}/ne_110m_admin_0_countries.shp"),
        ("rivers.geojson", "{}"),
    ] {
        let table = Table::read(&converter.convert(&data(name)), 0);
        let file = inside.replace("{}", data(name).to_str().unwrap());
        assert_matches(&table, &file, None);
    }
}

#[test]
fn values_stay_as_the_file_has_them() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("values.geojson"));
    let table = Table::read(&attempt, 0);
    let texts = |name: &str| table.texts(name);
    let some = |values: [&str; 4]| values.map(|value| Some(value.to_owned())).to_vec();
    assert_eq!(texts("code"), some(["007", "", "z", "+43"]));
    assert_eq!(texts("day"), some(["2020/01/02", "2020-13-45", "", "today"]));
    assert_eq!(
        texts("big"),
        [
            Some("9223372036854775000".to_owned()),
            None,
            Some("-1".to_owned()),
            None
        ]
    );
    // All rows, in the order of the source, also those without a shape or with an empty one.
    let shapes = table.shapes();
    assert_eq!(shapes.len(), 4);
    assert!(shapes[0].is_some() && shapes[1].is_none() && shapes[3].is_some());
    // GDAL 3.8 reads an empty polygon as no shape, and newer versions as a polygon without rings.
    assert!(shapes[2].as_ref().is_none_or(|wkb| wkb[5..] == [0; 4]));
    // The height stays.
    assert_eq!(shapes[0].as_ref().unwrap()[..5], [1, 0xe9, 0x03, 0, 0]);
}

#[test]
fn columns_of_types_that_gdal_leaves_out_are_kept() {
    let converter = Converter::start();
    let table = Table::read(&converter.convert(&fixture("other-types.gpkg")), 0);
    let types = [
        ("name", DataType::Utf8, "b"),
        ("big", DataType::Int64, "9000000000"),
        ("price", DataType::Float64, "1.25"),
        ("code", DataType::Utf8, "007"),
        ("seen", DataType::Utf8, "2020-01-02 03:04:05"),
        ("ok", DataType::Int64, "1"),
    ];
    for (number, (name, kind, value)) in types.into_iter().enumerate() {
        assert_eq!(table.columns[number], (name.to_owned(), kind));
        assert_eq!(table.texts(name)[1].as_deref(), Some(value), "{name}");
    }
    assert_eq!(table.columns[6], ("empty".to_owned(), DataType::Int64));
    assert_eq!(table.texts("empty"), [None, None]);
    // Binary data is left out, whatever its type is called.
    let rest: Vec<&str> = table.columns[7..].iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(rest, ["made", "shout", "geom"]);
    assert_eq!(table.texts("made"), [Some("1".into()), Some("1".into())]);
    assert_eq!(table.texts("shout"), [Some("A".into()), Some("B".into())]);
}

#[test]
fn a_geopackage_keeps_empty_shapes_heights_dates_and_binary_columns_out() {
    let converter = Converter::start();
    let table = Table::read(&converter.convert(&fixture("shapes.gpkg")), 0);
    assert_eq!(table.texts("n").len(), 6);
    let columns: Vec<&str> = table.columns.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(columns, ["n", "geom_text", "day", "moment", "flag", "geom"]);
    let shapes = table.shapes();
    assert!(shapes[3].is_none());
    // POINT Z, an empty point, an empty multipolygon and a curve that became straight lines.
    let kinds: Vec<Option<u32>> = shapes
        .iter()
        .map(|shape| {
            shape
                .as_ref()
                .map(|wkb| u32::from_le_bytes(wkb[1..5].try_into().unwrap()))
        })
        .collect();
    assert_eq!(kinds, [Some(1001), Some(1), Some(6), None, Some(3), Some(1002)]);
    assert_eq!(table.columns[2].1, DataType::Date32);
    assert!(matches!(table.columns[3].1, DataType::Timestamp(..)));
    assert_eq!(table.columns[4].1, DataType::Boolean);
    assert_eq!(table.texts("day")[0].as_deref(), Some("2020-02-29"));
    assert_eq!(table.texts("moment")[0].as_deref(), Some("2020-02-29T10:11:12.500Z"));
    assert_eq!(table.texts("flag")[0].as_deref(), Some("true"));
}

#[test]
fn a_csv_table_has_every_row() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("rows.csv"));
    assert_eq!(attempt.meta()["layers"][0]["skipped"], 2);
    let table = Table::read(&attempt, 0);
    assert_eq!(table.texts("code"), ["007", "8", "", "x y"].map(|v| Some(v.to_owned())));
    assert_eq!(
        table.columns.iter().map(|(_, kind)| kind.clone()).collect::<Vec<_>>(),
        [
            DataType::Utf8,
            DataType::Int64,
            DataType::Float64,
            DataType::Int64,
            DataType::Binary,
        ]
    );
    assert_eq!(
        table.texts("count"),
        [Some("5".to_owned()), None, Some("-2".to_owned()), None]
    );
    let shapes = table.shapes();
    assert_eq!(
        shapes.iter().map(Option::is_some).collect::<Vec<_>>(),
        [true, false, true, false]
    );
    assert!(table.geo["columns"][table.shape_column()].get("crs").is_none());

    let stations = Table::read(&converter.convert(&data("weather-stations.csv")), 0);
    let text = fs::read_to_string(data("weather-stations.csv")).unwrap();
    assert_eq!(stations.rows.num_rows(), text.lines().count() - 1);
}

#[test]
fn numbers_that_a_table_of_numbers_would_change_stay_text() {
    let converter = Converter::start();
    let table = Table::read(&converter.convert(&fixture("precise.csv")), 0);
    assert_eq!(table.columns[0].1, DataType::Utf8);
    assert_eq!(table.columns[1].1, DataType::Utf8);
    assert_eq!(table.columns[2].1, DataType::Float64);
    assert_eq!(table.columns[3].1, DataType::Int64);
    // All 17 digits of a float, as GDAL writes them.
    assert_eq!(table.columns[4].1, DataType::Float64);
    assert_eq!(
        table.texts("mixed"),
        ["9007199254740993", "0.5"].map(|v| Some(v.to_owned()))
    );
    assert_eq!(table.texts("long")[0].as_deref(), Some("0.12345678901234567890"));
}

#[test]
fn a_number_too_large_for_its_declared_type_is_kept() {
    let converter = Converter::start();
    let table = Table::read(&converter.convert(&fixture("oversized.gpkg")), 0);
    assert_eq!(table.columns[0].1, DataType::Int32);
    assert_eq!(table.texts("small"), [Some("100000".to_owned())]);
    assert_eq!(table.columns[1].1, DataType::Float64);
    assert_eq!(table.texts("single"), [Some("0.1".to_owned())]);
}

#[test]
fn a_geoparquet_table_keeps_every_type() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("types.parquet");
    // A point at 1 2.
    let mut point = vec![1, 1, 0, 0, 0];
    point.extend(1.0_f64.to_le_bytes());
    point.extend(2.0_f64.to_le_bytes());
    let columns: [(&str, ArrayRef); 4] = [
        ("big", Arc::new(UInt64Array::from(vec![Some(u64::MAX), None]))),
        ("name", Arc::new(StringArray::from(vec![Some(""), None]))),
        ("photo", Arc::new(BinaryArray::from(vec![Some(&b"x"[..]), None]))),
        (
            "geometry",
            Arc::new(BinaryArray::from(vec![Some(point.as_slice()), None])),
        ),
    ];
    let batch = RecordBatch::try_from_iter_with_nullable(columns.map(|(name, column)| (name, column, true))).unwrap();
    let geo = json!({"version": "1.1.0", "primary_column": "geometry",
        "columns": {"geometry": {"encoding": "WKB", "geometry_types": ["Point"]}}});
    let settings = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new("geo".to_owned(), geo.to_string())]))
        .build();
    let mut writer = ArrowWriter::try_new(File::create(&file).unwrap(), batch.schema(), Some(settings)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();

    let converter = Converter::start();
    let table = Table::read(&converter.convert(&file), 0);
    let kinds: Vec<_> = table
        .columns
        .iter()
        .map(|(name, kind)| (name.as_str(), kind.clone()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("big", DataType::UInt64),
            ("name", DataType::Utf8),
            ("geometry", DataType::Binary)
        ]
    );
    assert_eq!(table.texts("big"), [Some(u64::MAX.to_string()), None]);
    assert_eq!(table.texts("name"), [Some(String::new()), None]);
    assert_eq!(table.shapes(), [Some(point), None]);

    let places = Table::read(&converter.convert(&data("places.parquet")), 0);
    let file = File::open(data("places.parquet")).unwrap();
    let source = ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
    assert_eq!(
        places.rows.num_rows() as i64,
        source.metadata().file_metadata().num_rows()
    );
    for batch in source.build().unwrap().take(1) {
        let batch = batch.unwrap();
        for (number, field) in batch.schema().fields().iter().enumerate() {
            let Some(written) = places.rows.column_by_name(field.name()) else {
                continue;
            };
            let expected = cast(batch.column(number), written.data_type()).unwrap();
            assert_eq!(
                written.slice(0, expected.len()).as_ref(),
                expected.as_ref(),
                "{}",
                field.name()
            );
        }
    }
}

/// Each way to a table must work on a file far larger than the memory it is given.
#[test]
fn writing_a_table_takes_little_memory() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("table-memory");
    fs::create_dir_all(&folder).unwrap();
    // Values that differ, so that they do not shrink to almost nothing while they are written.
    let mut file = std::io::BufWriter::new(File::create(folder.join("large.csv")).unwrap());
    writeln!(file, "lon,lat,text").unwrap();
    let filler = "a".repeat(1000);
    for row in 0..600_000 {
        writeln!(file, "15,48,{row}{filler}").unwrap();
    }
    file.flush().unwrap();
    drop(file);
    run(Command::new("ogr2ogr").current_dir(&folder).args([
        "-f",
        "GPKG",
        "-a_srs",
        "EPSG:4326",
        "-nln",
        "t",
        "-lco",
        "FID=number",
        "-lco",
        "GEOMETRY_NAME=shape",
        "-lco",
        "SPATIAL_INDEX=NO",
        "large.gpkg",
        "large.csv",
        "-oo",
        "X_POSSIBLE_NAMES=lon",
        "-oo",
        "Y_POSSIBLE_NAMES=lat",
    ]));
    let spec = json!({
        "columns": [["lon", "String", null], ["lat", "String", null], ["text", "String", null]],
        "row_column": "number", "shape_column": "shape", "shape_name": "geometry", "crs": null,
    });
    fs::write(folder.join("spec.json"), spec.to_string()).unwrap();

    let program = env!("CARGO_BIN_EXE_geotrove-convert");
    for arguments in [
        "csv-table large.csv table.parquet",
        "gpkg-table large.gpkg spec.json table.parquet",
        "parquet-table table.parquet again.parquet",
    ] {
        // Kilobytes, less than half of what the source holds.
        let script = format!("ulimit -v 300000 && exec \"$0\" read {arguments}");
        let output = run(Command::new("bash").args(["-c", &script, program]).current_dir(&folder));
        assert_eq!(String::from_utf8_lossy(&output.stdout), r#"{"Ok":null}"#, "{arguments}");
    }
    let file = File::open(folder.join("again.parquet")).unwrap();
    let written = ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
    assert_eq!(written.metadata().file_metadata().num_rows(), 600_000);
    fs::remove_dir_all(&folder).unwrap();
}
