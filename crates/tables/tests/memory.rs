//! In a file of its own, because the memory of a process is that of all its tests.

mod support;

use std::fs;
use std::sync::Arc;

use arrow_array::{ArrayRef, StringArray};
use serde_json::json;
use support::{filter, write};

/// Peak memory of this process, in bytes.
fn peak() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("VmHWM")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() * 1024
}

/// The file holds the text once, and 100 000 rows of a megabyte would be 100 GB.
#[tokio::test]
async fn a_long_text_that_many_rows_repeat_takes_little_memory() {
    let text = "x".repeat(900_000);
    let few: ArrayRef = Arc::new(StringArray::from_iter_values((0..200).map(|_| &text)));
    let table = write(vec![("text", few)], 200);
    // Starts the count again, because writing the file took more than reading it may.
    fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak();
    let rows = table
        .rows(json!({ "filters": [filter("text", "equal", json!("x"))], "columns": ["text"] }))
        .await
        .unwrap();
    assert_eq!(rows.fitting, 0);
    let taken = peak().saturating_sub(before);
    assert!(taken < 40 << 20, "took {taken} bytes");
}
