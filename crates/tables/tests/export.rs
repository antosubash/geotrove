//! The exported files hold the rows of the source, as GDAL reads both.

mod support;

use std::process::Command;
use std::sync::Arc;

use arrow_array::Array;
use arrow_array::{
    ArrayRef, BinaryArray, Decimal128Array, DictionaryArray, Float64Array, Int64Array, ListArray, StringArray,
    TimestampNanosecondArray, TimestampSecondArray, types::Int32Type,
};
use arrow_buffer::OffsetBuffer;
use arrow_schema::Field;
use geotrove_tables::{ExportAsked, Format};
use parquet::file::metadata::KeyValue;
use serde_json::{Value, json};
use support::{Written, data, write, write_about};

fn export(table: &Written, format: Format) -> String {
    let asked = ExportAsked {
        layer: None,
        format,
        system: "EPSG:3035".to_owned(),
    };
    let mut text = String::new();
    let table = table.open().unwrap();
    table
        .export(&asked, &mut |piece| {
            assert!(piece.len() <= 64 << 10);
            text.push_str(piece);
            Ok(())
        })
        .unwrap();
    text
}

/// A table with the given shapes, as the converter writes it.
fn with_shapes(mut columns: Vec<(&str, ArrayRef)>, shapes: Vec<Option<Vec<u8>>>) -> Written {
    let shapes: Vec<Option<&[u8]>> = shapes.iter().map(Option::as_deref).collect();
    columns.push(("shape", Arc::new(BinaryArray::from_opt_vec(shapes))));
    let geo = json!({ "version": "1.1.0", "primary_column": "shape", "columns": { "shape": { "encoding": "WKB" } } });
    write_about(columns, 2, vec![KeyValue::new("geo".to_owned(), geo.to_string())])
}

fn point(kind: u32, at: &[f64]) -> Vec<u8> {
    let mut wkb = vec![1];
    wkb.extend(kind.to_le_bytes());
    wkb.extend(at.iter().flat_map(|value| value.to_le_bytes()));
    wkb
}

/// The features of a file as GDAL reads them.
fn features(path: &str) -> Value {
    let out = Command::new("ogrinfo")
        .args(["-json", "-features", path])
        .output()
        .expect("ogrinfo is needed for these tests (install GDAL)");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let mut answer: Value = serde_json::from_slice(&out.stdout).unwrap();
    answer["layers"][0]["features"].take()
}

#[test]
fn geojson_holds_what_gdal_reads_in_the_source() {
    use geozero::{CoordDimensions, ToWkb, geojson::GeoJson};

    let source = features(&format!("/vsizip/{}", data("countries.shp.zip")));
    let source = source.as_array().unwrap();
    let text = |name: &str| -> ArrayRef {
        let values = source.iter().map(|row| row["properties"][name].as_str());
        Arc::new(values.collect::<StringArray>())
    };
    let whole: ArrayRef = Arc::new(
        source
            .iter()
            .map(|row| row["properties"]["POP_EST"].as_f64())
            .collect::<Float64Array>(),
    );
    let shapes = source.iter().map(|row| {
        let shape = row["geometry"].to_string();
        Some(GeoJson(&shape).to_wkb(CoordDimensions::default()).unwrap())
    });
    let columns = vec![("NAME", text("NAME")), ("NAME_AR", text("NAME_AR")), ("POP_EST", whole)];
    let table = with_shapes(columns, shapes.collect());

    let path = table.folder.path().join("out.geojson");
    std::fs::write(&path, export(&table, Format::Geojson)).unwrap();
    let ours = features(path.to_str().unwrap());
    let ours = ours.as_array().unwrap();
    assert_eq!(ours.len(), source.len());
    for (ours, source) in ours.iter().zip(source) {
        for name in ["NAME", "NAME_AR"] {
            assert_eq!(ours["properties"][name], source["properties"][name]);
        }
        assert_eq!(
            ours["properties"]["POP_EST"].as_f64(),
            source["properties"]["POP_EST"].as_f64()
        );
        let diff = first_difference(&ours["geometry"], &source["geometry"]);
        assert_eq!(diff, None);
    }
}

#[test]
fn csv_keeps_texts_from_running_as_formulas_and_numbers_as_numbers() {
    let texts = [
        Some("=1+1"),
        Some("@here"),
        Some("-3"),
        Some("say \"a, b\"\nthen"),
        None,
    ];
    let table = with_shapes(
        vec![
            ("=name", Arc::new(StringArray::from(texts.to_vec()))),
            (
                "depth",
                Arc::new(Float64Array::from(vec![
                    Some(-3.5),
                    Some(f64::NAN),
                    Some(f64::INFINITY),
                    Some(0.0),
                    None,
                ])),
            ),
            ("count", Arc::new(Int64Array::from(vec![-1, 2, 3, 4, 5]))),
        ],
        vec![
            Some(point(1, &[16.0, 48.0])),
            Some(point(1001, &[16.0, 48.0, -5.0])),
            None,
            Some(vec![9]),
            None,
        ],
    );

    let expected = "'=name,depth,count,\"shape (WKT, EPSG:3035)\"\r\n\
                    '=1+1,-3.5,-1,POINT(16 48)\r\n\
                    '@here,,2,POINT Z (16 48 -5)\r\n\
                    '-3,inf,3,\r\n\
                    \"say \"\"a, b\"\"\nthen\",0.0,4,\r\n\
                    ,,5,\r\n";
    assert_eq!(export(&table, Format::Csv), expected);
}

#[test]
fn a_list_and_a_long_text_are_written_whole() {
    let lists = ListArray::from_iter_primitive::<Int32Type, _, _>([Some(vec![Some(1), Some(2)])]);
    let long = "é".repeat(100_000);
    let table = write(
        vec![
            ("list", Arc::new(lists) as ArrayRef),
            ("long", Arc::new(StringArray::from(vec![long.as_str()]))),
        ],
        1,
    );

    assert_eq!(
        export(&table, Format::Csv),
        format!("list,long\r\n\"[1, 2]\",{long}\r\n")
    );
    let json: Value = serde_json::from_str(&export(&table, Format::Geojson)).unwrap();
    assert_eq!(json["features"][0]["properties"]["long"], long.as_str());
    assert_eq!(json["features"][0]["geometry"], Value::Null);
}

fn first_difference(a: &Value, b: &Value) -> Option<(Value, Value)> {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).find_map(|(x, y)| first_difference(x, y))
        }
        (Value::Object(x), Value::Object(y)) if x.len() == y.len() => {
            x.iter().find_map(|(key, x)| first_difference(x, &y[key]))
        }
        // The last digit of a number depends on who read it.
        _ => match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => ((x - y).abs() > 1e-9).then(|| (a.clone(), b.clone())),
            _ => (a != b).then(|| (a.clone(), b.clone())),
        },
    }
}

/// A collection of the given parts, each a whole shape in WKB.
fn parts(kind: u32, parts: &[Vec<u8>]) -> Vec<u8> {
    let mut wkb = vec![1];
    wkb.extend(kind.to_le_bytes());
    wkb.extend(u32::try_from(parts.len()).unwrap().to_le_bytes());
    wkb.extend(parts.concat());
    wkb
}

#[test]
fn measures_are_named_and_surfaces_of_triangles_become_polygons() {
    // A triangle is one ring of four points.
    let mut triangle = vec![1];
    triangle.extend([17_u32, 1, 4].iter().flat_map(|value| value.to_le_bytes()));
    for value in [0.0_f64, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
        triangle.extend(value.to_le_bytes());
    }
    let tin = parts(16, &[triangle]);
    let shapes = vec![
        Some(point(2001, &[1.0, 2.0, 7.0])),
        Some(point(3001, &[1.0, 2.0, 3.0, 7.0])),
        Some(parts(2004, &[point(2001, &[1.0, 2.0, 7.0])])),
        Some(parts(7, &[tin])),
    ];
    let table = with_shapes(vec![("n", Arc::new(Int64Array::from(vec![1, 2, 3, 4])))], shapes);

    let csv = export(&table, Format::Csv);
    let lines: Vec<&str> = csv.split("\r\n").skip(1).collect();
    assert_eq!(lines[0], "1,POINT M (1 2 7)");
    assert_eq!(lines[1], "2,POINT ZM (1 2 3 7)");
    assert_eq!(lines[2], "3,MULTIPOINT M (1 2 7)");
    assert_eq!(lines[3], "4,\"GEOMETRYCOLLECTION(MULTIPOLYGON(((0 0,0 1,1 0,0 0))))\"");

    let json: Value = serde_json::from_str(&export(&table, Format::Geojson)).unwrap();
    assert_eq!(json["features"][0]["geometry"]["coordinates"], json!([1, 2]));
    let surface = &json["features"][3]["geometry"]["geometries"][0];
    assert_eq!(surface["type"], "MultiPolygon");
    assert_eq!(surface["coordinates"], json!([[[[0, 0], [0, 1], [1, 0], [0, 0]]]]));
}

#[test]
fn a_name_from_the_file_cannot_start_a_formula_in_the_header() {
    let geo = json!({ "primary_column": "=shape" });
    let table = write_about(
        vec![("=shape", Arc::new(BinaryArray::from_opt_vec(vec![None])) as ArrayRef)],
        1,
        vec![KeyValue::new("geo".to_owned(), geo.to_string())],
    );

    assert_eq!(export(&table, Format::Csv), "\"'=shape (WKT, EPSG:3035)\"\r\n\"\"\r\n");
}

#[test]
fn decimals_keep_every_digit_and_stay_numbers() {
    let decimals = Decimal128Array::from(vec![-123_456_789_012_345_678_i128]).with_precision_and_scale(20, 2);
    let names: DictionaryArray<Int32Type> = vec!["=a"].into_iter().collect();
    let table = write(
        vec![
            ("amount", Arc::new(decimals.unwrap()) as ArrayRef),
            ("name", Arc::new(names)),
            ("empty", Arc::new(StringArray::from(vec![""]))),
        ],
        1,
    );

    assert_eq!(
        export(&table, Format::Csv),
        "amount,name,empty\r\n-1234567890123456.78,'=a,\r\n"
    );
    let json = export(&table, Format::Geojson);
    let expected = r#""amount":-1234567890123456.78,"name":"=a","empty":"""#;
    assert!(json.contains(expected), "{json}");
}

#[test]
fn times_with_a_named_zone_are_written_in_utc() {
    let times = TimestampNanosecondArray::from(vec![1_500_000_000_i64]).with_timezone("UTC");
    let zoned = TimestampSecondArray::from(vec![0]).with_timezone("Europe/Vienna");
    let item = Field::new_list_field(zoned.data_type().clone(), true);
    let lists = ListArray::new(Arc::new(item), OffsetBuffer::from_lengths([1]), Arc::new(zoned), None);
    let table = write(vec![("at", Arc::new(times) as ArrayRef), ("list", Arc::new(lists))], 1);

    let csv = export(&table, Format::Csv);
    assert!(csv.contains("1970-01-01T00:00:01.500Z,"), "{csv}");
    assert!(csv.contains("[1970-01-01T"), "{csv}");
}

#[test]
fn a_missing_height_costs_only_the_heights_in_geojson() {
    let shapes = vec![Some(point(1001, &[1.0, 2.0, f64::NAN]))];
    let table = with_shapes(vec![("n", Arc::new(Int64Array::from(vec![1])))], shapes);

    assert_eq!(
        export(&table, Format::Csv).split("\r\n").nth(1),
        Some("1,POINT Z (1 2 NaN)")
    );
    let json: Value = serde_json::from_str(&export(&table, Format::Geojson)).unwrap();
    assert_eq!(json["features"][0]["geometry"]["coordinates"], json!([1, 2]));
}
