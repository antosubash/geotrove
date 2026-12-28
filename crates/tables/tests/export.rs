//! The exported files hold the rows of the source, as GDAL reads both.

mod support;

use std::process::Command;
use std::sync::Arc;

use arrow_array::{ArrayRef, BinaryArray, Float64Array, Int64Array, ListArray, StringArray, types::Int32Type};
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
                    '@here,,2,POINT(16 48 -5)\r\n\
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
