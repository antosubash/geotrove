//! In a file of its own, because the memory of a process is that of all its tests.

mod support;

use std::fs;
use std::sync::Arc;

use arrow_array::{ArrayRef, BinaryArray};
use geotrove_tables::{ExportAsked, Format};
use parquet::file::metadata::KeyValue;
use serde_json::json;
use support::write_about;

/// Peak memory of this process, in bytes.
fn peak() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("VmHWM")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() * 1024
}

/// The file holds the shape once, and every row gets a copy of it when it is read.
#[test]
fn a_long_shape_that_many_rows_repeat_is_read_a_few_rows_at_a_time() {
    let shape = vec![0_u8; 900_000];
    let shapes: Vec<&[u8]> = vec![&shape; 200];
    let geo = json!({ "primary_column": "shape" }).to_string();
    let table = write_about(
        vec![("shape", Arc::new(BinaryArray::from(shapes)) as ArrayRef)],
        200,
        vec![KeyValue::new("geo".to_owned(), geo)],
    );
    let table = table.open().unwrap();
    let asked = ExportAsked {
        layer: None,
        format: Format::Csv,
        system: String::new(),
    };
    // Starts the count again, because writing the file took more than reading it may.
    fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak();
    table.export(&asked, &mut |_| Ok(())).unwrap();
    let taken = peak().saturating_sub(before);
    assert!(taken < 80 << 20, "took {taken} bytes");
}
