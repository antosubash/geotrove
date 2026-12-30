//! A CSV or Parquet file without places becomes a table, if the app asks for that.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arrow_array::{ArrayRef, BinaryArray, Date32Array, Int64Array, StringArray};
use serde_json::{Value, json};
use support::{Attempt, Converter, written};

const NO_COORDINATES: &str =
    "This file has no coordinate columns. Name them longitude and latitude, lon and lat, or x and y";
const NO_PLACES: &str =
    "No row of this file has coordinates in degrees. Longitude runs from -180 to 180, latitude from -90 to 90";

fn file(name: &str, text: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plain");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    fs::write(&path, text).unwrap();
    path
}

/// Hands over a CSV or Parquet file as a worker does that takes tables.
fn offer(converter: &Converter, path: &Path, order: Value) -> Attempt {
    let format = path.extension().unwrap().to_str().unwrap();
    let mut all = json!({"kind": "vector", "format": format});
    all.as_object_mut().unwrap().extend(order.as_object().unwrap().clone());
    let attempt = converter.hand_over(path, &format!("source.{format}"), &all);
    attempt.go();
    attempt
}

fn or_table(converter: &Converter, path: &Path) -> Attempt {
    offer(converter, path, json!({"or_table": true}))
}

#[test]
fn a_csv_without_coordinates_becomes_a_table() {
    let converter = Converter::start();
    let path = file("codes.csv", "code;name;share\n007;Krems;1,5\n012;Stein;\n");
    let attempt = or_table(&converter, &path);
    let meta = attempt.meta();

    assert_eq!(meta["kind"], "table");
    assert_eq!(meta["columns"], json!(["code", "name", "share"]));
    assert_eq!(
        meta["layers"],
        json!([{"name": "source", "source": {"rows": 2, "columns": [
            {"name": "code", "type": "String"},
            {"name": "name", "type": "String"},
            {"name": "share", "type": "Real"},
        ]}}])
    );
    assert!(attempt.has("work/table-0.parquet"));
    assert!(!attempt.has("work/vector.pmtiles"));
}

#[test]
fn without_the_order_it_is_refused_as_before() {
    let converter = Converter::start();
    let result = offer(&converter, &file("old.csv", "name,height\nKrems,203\n"), json!({})).result();
    assert_eq!(result["ok"], false);
    assert_eq!(result["reason"], NO_COORDINATES);
}

#[test]
fn coordinates_found_by_name_still_make_a_map() {
    let converter = Converter::start();
    let path = file("places.csv", "lon,lat,name\n15.6,48.4,Krems\n,,nowhere\n");
    let attempt = or_table(&converter, &path);
    let meta = attempt.meta();

    assert_eq!(meta["layers"][0]["skipped"], 1, "{meta}");
    assert_eq!(meta["kind"], Value::Null, "{meta}");
    assert!(attempt.has("work/vector.pmtiles"));
}

#[test]
fn columns_without_degrees_make_a_table() {
    let converter = Converter::start();
    let meta = or_table(&converter, &file("metres.csv", "x,y\n500000,5300000\n")).meta();

    assert_eq!(meta["kind"], "table");
    assert_eq!(meta["layers"][0]["source"]["rows"], 1);
}

#[test]
fn chosen_columns_without_degrees_are_refused() {
    let converter = Converter::start();
    let path = file("chosen.csv", "east,north\n500000,5300000\n");
    let order = json!({"or_table": true, "coordinates": ["east", "north"]});
    assert_eq!(offer(&converter, &path, order).result()["reason"], NO_PLACES);
}

#[test]
fn parquet_without_shapes_keeps_its_types() {
    let converter = Converter::start();
    let columns: [(&str, ArrayRef); 3] = [
        ("country", Arc::new(StringArray::from(vec![Some("AT"), None]))),
        ("year", Arc::new(Int64Array::from(vec![2020, 2021]))),
        ("day", Arc::new(Date32Array::from(vec![0, 1]))),
    ];
    let meta = or_table(&converter, &written("plain-types.parquet", columns, None)).meta();

    assert_eq!(meta["kind"], "table");
    assert_eq!(
        meta["layers"][0]["source"],
        json!({"rows": 2, "columns": [
            {"name": "country", "type": "String"},
            {"name": "year", "type": "Integer64"},
            {"name": "day", "type": "Date"},
        ]})
    );
}

#[test]
fn a_broken_geo_entry_is_no_table() {
    let converter = Converter::start();
    let columns: [(&str, ArrayRef); 1] = [("name", Arc::new(StringArray::from(vec!["a"])))];
    let path = written("plain-broken.parquet", columns, Some(json!("nonsense")));
    assert_eq!(or_table(&converter, &path).result()["ok"], false);
}

#[test]
fn a_header_alone_is_a_table_and_an_empty_file_is_not() {
    let converter = Converter::start();
    let meta = or_table(&converter, &file("header.csv", "name,height\n")).meta();
    assert_eq!(meta["kind"], "table");
    assert_eq!(meta["layers"][0]["source"]["rows"], 0);

    assert_eq!(or_table(&converter, &file("empty.csv", "")).result()["ok"], false);
}

/// The size that a table may take is asked for before it is written, and what it takes stays below it.
#[test]
fn a_table_of_many_short_rows_fits_in_the_room_it_asks_for() {
    let converter = Converter::start();
    let text = format!("a,b,c\n{}", "1,2,3\n".repeat(100_000));
    let path = file("many.csv", &text);
    let attempt = converter.hand_over(
        &path,
        "source.csv",
        &json!({"kind": "vector", "format": "csv", "or_table": true}),
    );
    let size = attempt.json("size.json");
    attempt.go();
    assert_eq!(attempt.meta()["layers"][0]["source"]["rows"], 100_000);

    let taken = fs::metadata(attempt.output("table-0.parquet")).unwrap().len();
    assert!(taken < size["bytes"].as_u64().unwrap(), "{taken} {size}");
}

fn texts(values: &[&str]) -> ArrayRef {
    Arc::new(StringArray::from(values.to_vec()))
}

fn bytes(values: &[&[u8]]) -> ArrayRef {
    Arc::new(BinaryArray::from(values.to_vec()))
}

/// As before tables: from the names of the columns alone, without reading the rows or asking for room.
#[test]
fn a_parquet_file_without_places_is_refused_at_once_without_the_order() {
    let converter = Converter::start();
    let columns: [(&str, ArrayRef); 2] = [("name", texts(&["a"])), ("code", texts(&["b"]))];
    let attempt = offer(&converter, &written("plain-refused.parquet", columns, None), json!({}));
    let result = attempt.result();

    assert_eq!(result["reason"], NO_COORDINATES);
    assert_eq!(result["columns"], json!(["name", "code"]));
    assert!(!attempt.has("size.json"));
}

/// The owner chooses by the names that the file has, not by those that the table gives them.
#[test]
fn the_columns_to_choose_from_are_those_of_the_file() {
    let converter = Converter::start();
    let columns: [(&str, ArrayRef); 4] = [
        ("Pos", texts(&["a"])),
        ("pos", texts(&["b"])),
        ("east", bytes(&[b"15"])),
        ("n", Arc::new(Int64Array::from(vec![1]))),
    ];
    let meta = or_table(&converter, &written("plain-names.parquet", columns, None)).meta();

    assert_eq!(meta["columns"], json!(["Pos", "pos", "east", "n"]));
    assert_eq!(
        meta["layers"][0]["source"]["columns"],
        json!([
            {"name": "Pos", "type": "String"},
            {"name": "pos_2", "type": "String"},
            {"name": "east", "type": "Binary"},
            {"name": "n", "type": "Integer64"},
        ])
    );
}

#[test]
fn a_single_column_offers_no_choice() {
    let converter = Converter::start();
    let meta = or_table(&converter, &file("single.csv", "name\nKrems\n")).meta();
    assert_eq!(meta["columns"], json!([]));
}

#[test]
fn a_file_of_binary_columns_alone_has_no_table() {
    let converter = Converter::start();
    let columns: [(&str, ArrayRef); 1] = [("blob", bytes(&[b"x"]))];
    let result = or_table(&converter, &written("plain-blob.parquet", columns, None)).result();
    assert_eq!(result["reason"], NO_COORDINATES);
}

/// Text that is stored as bytes places rows as well, so the owner can still choose it.
#[test]
fn binary_columns_alone_still_offer_the_choice() {
    let converter = Converter::start();
    let columns: [(&str, ArrayRef); 2] = [("east", bytes(&[b"15.6"])), ("north", bytes(&[b"48.4"]))];
    let result = or_table(&converter, &written("plain-bytes.parquet", columns, None)).result();
    assert_eq!(result["columns"], json!(["east", "north"]), "{result}");
}
