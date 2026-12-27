//! A file that is made to take all memory or time, or is damaged, ends in an error.

mod support;

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use arrow_array::{ArrayRef, Int64Array, StringArray};
use geotrove_tables::{RowsAsked, TableError};
use serde_json::json;
use support::{Written, write};
use tokio::time::Instant;

fn numbers() -> Written {
    let numbers: ArrayRef = Arc::new(Int64Array::from_iter_values(0..1000));
    write(vec![("n", numbers)], 1000)
}

#[tokio::test]
async fn a_value_that_is_too_large_is_not_unpacked() {
    let text = "x".repeat(65 << 20);
    let table = write(vec![("text", Arc::new(StringArray::from(vec![text])) as ArrayRef)], 1);
    let asked = json!({ "columns": ["text"] });
    assert!(matches!(table.rows(asked).await, Err(TableError::TooLarge)));
    // Counting the rows needs none of the values.
    assert_eq!(table.summary(json!({})).await.unwrap().fitting, 1);
}

#[tokio::test]
async fn a_page_that_claims_to_be_huge_is_refused() {
    let text = "x".repeat(1_100_000);
    let table = write(vec![("text", Arc::new(StringArray::from(vec![text])) as ArrayRef)], 1);
    let mut bytes = fs::read(table.path()).unwrap();
    // After the name of the format come the fields of the page: its type, and its size once unpacked.
    assert_eq!((bytes[4], bytes[6]), (0x15, 0x15));
    let size = &mut bytes[7..11];
    assert!(size[2] & 0x80 != 0 && size[3] & 0x80 == 0, "a number of four bytes");
    // 134 MB.
    size.copy_from_slice(&[0xfe, 0xff, 0xff, 0x7f]);
    fs::write(table.path(), &bytes).unwrap();
    assert!(matches!(table.rows(json!({})).await, Err(TableError::TooLarge)));
}

#[tokio::test]
async fn a_damaged_file_is_an_error() {
    let whole = fs::read(numbers().path()).unwrap();
    for (what, damaged) in [
        ("empty", Vec::new()),
        ("cut off", whole[..whole.len() / 2].to_vec()),
        ("without its start", whole[whole.len() / 2..].to_vec()),
        ("another file", b"not a table at all, only text".to_vec()),
    ] {
        let table = numbers();
        fs::write(table.path(), damaged).unwrap();
        assert!(table.rows(json!({})).await.is_err(), "{what}");
    }
    // Whichever byte is wrong, there is an answer or an error, never a crash.
    for at in (0..whole.len()).step_by(7) {
        let table = numbers();
        let mut damaged = whole.clone();
        damaged[at] ^= 0xff;
        fs::write(table.path(), damaged).unwrap();
        let _ = table.rows(json!({ "sort": { "column": "n" } })).await;
    }
}

#[tokio::test]
async fn a_question_ends_when_its_time_is_over() {
    let written = numbers();
    let table = written.open().await.unwrap();
    let asked = RowsAsked::default();
    let late = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
    assert!(matches!(
        table.answer_rows(&asked, late).await,
        Err(TableError::TooSlow)
    ));
}
