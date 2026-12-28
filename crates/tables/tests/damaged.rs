mod support;

use std::fs;
use std::sync::Arc;

use arrow_array::{ArrayRef, Int64Array};
use serde_json::json;
use support::{Written, write};

fn numbers() -> Written {
    let numbers: ArrayRef = Arc::new(Int64Array::from_iter_values(0..1000));
    write(vec![("n", numbers)], 1000)
}

#[test]
fn a_damaged_file_is_an_error() {
    let whole = fs::read(numbers().path()).unwrap();
    for (what, damaged) in [
        ("empty", Vec::new()),
        ("cut off", whole[..whole.len() / 2].to_vec()),
        ("without its start", whole[whole.len() / 2..].to_vec()),
        ("another file", b"not a table at all, only text".to_vec()),
    ] {
        let table = numbers();
        fs::write(table.path(), damaged).unwrap();
        assert!(table.rows(json!({})).is_err(), "{what}");
    }
}
