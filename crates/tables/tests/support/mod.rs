//! Writes tables the way the converter does, and asks GDAL the same questions in SQL.

// Each test file uses its own part of these.
#![allow(dead_code)]

use std::fs::File;
use std::ops::Range;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use arrow_array::{ArrayRef, BinaryArray, Float64Array, Int64Array, RecordBatch, StringArray};
use bytes::Bytes;
use geotrove_tables::{Rows, RowsAsked, Source, Summaries, SummaryAsked, Table, TableError};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use serde_json::{Value, json};
use tempfile::TempDir;

pub fn data(name: &str) -> String {
    format!("{}/../../tests/data/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn ogrinfo(args: &[&str]) -> Value {
    let out = Command::new("ogrinfo")
        .args(["-json", "-features", "-oo", "AUTODETECT_TYPE=YES"])
        .args(args)
        .output()
        .expect("ogrinfo is needed for these tests (install GDAL)");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {error}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn properties(answer: &Value) -> Vec<Value> {
    let features = answer["layers"][0]["features"].as_array().unwrap();
    features.iter().map(|feature| feature["properties"].clone()).collect()
}

/// The rows that GDAL finds with a query in the dialect of SQLite, each with its values by name.
pub fn sql(file: &str, query: &str) -> Vec<Value> {
    properties(&ogrinfo(&["-dialect", "SQLITE", "-sql", query, &data(file)]))
}

pub struct Written {
    pub folder: TempDir,
}

impl Written {
    pub fn path(&self) -> PathBuf {
        self.folder.path().join("table-0.parquet")
    }

    pub fn open(&self) -> Result<Table<Stored>, TableError> {
        Table::open(Stored(std::fs::read(self.path()).unwrap().into()))
    }

    pub fn rows(&self, asked: Value) -> Result<Rows, TableError> {
        let asked: RowsAsked = serde_json::from_value(asked).unwrap();
        self.open()?.answer_rows(&asked)
    }

    pub fn summary(&self, asked: Value) -> Result<Summaries, TableError> {
        let asked: SummaryAsked = serde_json::from_value(asked).unwrap();
        self.open()?.answer_summary(&asked)
    }
}

#[derive(Clone)]
pub struct Stored(Bytes);

impl Source for Stored {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }

    fn read(&self, range: Range<u64>) -> std::io::Result<Bytes> {
        let part = usize::try_from(range.start).unwrap()..usize::try_from(range.end).unwrap();
        self.0
            .get(part)
            .map(|part| self.0.slice_ref(part))
            .ok_or_else(|| std::io::ErrorKind::UnexpectedEof.into())
    }
}

/// Writes a table with a row group for every `group_rows` rows.
pub fn write(columns: Vec<(&str, ArrayRef)>, group_rows: usize) -> Written {
    write_about(columns, group_rows, vec![])
}

/// The same, with entries about the file, such as `geo` of GeoParquet.
pub fn write_about(columns: Vec<(&str, ArrayRef)>, group_rows: usize, about: Vec<KeyValue>) -> Written {
    let batch =
        RecordBatch::try_from_iter_with_nullable(columns.into_iter().map(|(name, values)| (name, values, true)));
    let batch = batch.unwrap();
    let written = Written {
        folder: tempfile::tempdir().unwrap(),
    };
    let settings = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::default()))
        .set_key_value_metadata(Some(about))
        .build();
    let file = File::create(written.path()).unwrap();
    let mut writer = ArrowWriter::try_new(file, batch.schema(), Some(settings)).unwrap();
    for start in (0..batch.num_rows()).step_by(group_rows) {
        writer
            .write(&batch.slice(start, group_rows.min(batch.num_rows() - start)))
            .unwrap();
        writer.flush().unwrap();
    }
    writer.close().unwrap();
    written
}

/// The table of a layer of a test file, with a few rows in each row group and shapes at the end.
pub fn table_of(file: &str, layer: Option<&str>) -> Written {
    let path = data(file);
    let mut args = vec![path.as_str()];
    args.extend(layer);
    let answer = ogrinfo(&args);
    let rows = properties(&answer);
    let fields = answer["layers"][0]["fields"].as_array().unwrap();
    let mut columns: Vec<(&str, ArrayRef)> = fields
        .iter()
        .map(|field| {
            let name = field["name"].as_str().unwrap();
            let values = rows.iter().map(|row| &row[name]);
            let values: ArrayRef = match field["type"].as_str().unwrap() {
                "Integer" | "Integer64" => Arc::new(values.map(Value::as_i64).collect::<Int64Array>()),
                "Real" => Arc::new(values.map(Value::as_f64).collect::<Float64Array>()),
                _ => Arc::new(values.map(Value::as_str).collect::<StringArray>()),
            };
            (name, values)
        })
        .collect();
    let shapes: ArrayRef = Arc::new(BinaryArray::from_iter_values(rows.iter().map(|_| b"shape")));
    columns.push(("geometry", shapes));
    write(columns, 50)
}

/// Each row with its values by name, as `sql` gives them.
pub fn by_name(rows: &Rows) -> Vec<Value> {
    let names: Vec<&str> = rows
        .columns
        .iter()
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    let rows = rows.rows.iter();
    rows.map(|row| {
        names
            .iter()
            .zip(row)
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect()
    })
    .collect()
}

/// The same values, but for how the last digits of a sum were rounded.
#[track_caller]
pub fn assert_close(ours: &Value, theirs: &Value) {
    let same = match (ours, theirs) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
        }
        _ => ours == theirs,
    };
    assert!(same, "{ours} is not {theirs}");
}

pub fn filter(column: &str, is: &str, value: Value) -> Value {
    json!({ "column": column, "is": is, "value": value })
}

/// The field and the text of a refusal.
#[track_caller]
pub fn refusal<T>(answer: Result<T, TableError>) -> (String, String) {
    match answer {
        Err(TableError::Refused { field, message }) => (field, message),
        Err(error) => panic!("not a refusal: {error}"),
        Ok(_) => panic!("this was answered"),
    }
}
