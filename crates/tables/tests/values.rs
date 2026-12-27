//! Types and values that the test files do not have, and questions that cannot be answered.

mod support;

use std::sync::Arc;

use arrow_array::types::Int32Type;
use arrow_array::{
    ArrayRef, BooleanArray, Date32Array, Decimal128Array, Float32Array, Float64Array, Int64Array, ListArray,
    StringArray, TimestampMillisecondArray, TimestampNanosecondArray, UInt64Array,
};
use geotrove_tables::{RowsAsked, SummaryAsked};
use serde_json::{Value, json};
use support::{Written, filter, refusal, write};

/// Three rows, of which the last is empty.
fn odd() -> Written {
    let list = ListArray::from_iter_primitive::<Int32Type, _, _>([Some(vec![Some(1)]), None, None]);
    let price = Decimal128Array::from(vec![Some(1050), Some(-25), None]);
    let columns: Vec<(&str, ArrayRef)> = vec![
        (
            "flag",
            Arc::new(BooleanArray::from(vec![Some(true), Some(false), None])),
        ),
        ("huge", Arc::new(UInt64Array::from(vec![Some(u64::MAX), Some(1), None]))),
        (
            "single",
            Arc::new(Float32Array::from(vec![Some(0.1), Some(2.5), Some(f32::NAN)])),
        ),
        (
            "real",
            Arc::new(Float64Array::from(vec![
                Some(f64::INFINITY),
                Some(-0.0),
                Some(f64::NAN),
            ])),
        ),
        ("price", Arc::new(price.with_precision_and_scale(10, 2).unwrap())),
        ("day", Arc::new(Date32Array::from(vec![Some(18321), Some(-1), None]))),
        (
            "moment",
            Arc::new(
                TimestampMillisecondArray::from(vec![Some(1_582_971_072_500), Some(0), None]).with_timezone("+00:00"),
            ),
        ),
        (
            "local",
            Arc::new(TimestampNanosecondArray::from(vec![Some(0), Some(1_000), None])),
        ),
        (
            "text",
            Arc::new(StringArray::from(vec![
                Some("Ärger"),
                Some("x".repeat(201).as_str()),
                Some(""),
            ])),
        ),
        ("list", Arc::new(list)),
    ];
    write(columns, 2)
}

#[tokio::test]
async fn every_type_is_shown_as_json() {
    let rows = odd().rows(json!({})).await.unwrap();
    let kinds: Vec<&str> = rows
        .columns
        .iter()
        .map(|column| column["type"].as_str().unwrap())
        .collect();
    // A list cannot be asked about.
    let expected = [
        "boolean", "integer", "number", "number", "number", "date", "time", "time", "text",
    ];
    assert_eq!(kinds, expected);
    let long = format!("{}…", "x".repeat(200));
    assert_eq!(
        json!(rows.rows),
        json!([
            [
                true,
                u64::MAX,
                0.1,
                "Infinity",
                10.5,
                "2020-02-29",
                "2020-02-29T10:11:12.500Z",
                "1970-01-01T00:00:00",
                "Ärger"
            ],
            [
                false,
                1,
                2.5,
                0.0,
                -0.25,
                "1969-12-31",
                "1970-01-01T00:00:00Z",
                "1970-01-01T00:00:00.000001",
                long
            ],
            [null, null, null, null, null, null, null, null, null],
        ])
    );
}

#[tokio::test]
async fn every_type_can_be_filtered() {
    let odd = odd();
    let cases = [
        (filter("flag", "equal", json!(true)), 1),
        (filter("flag", "not_equal", json!(true)), 1),
        (filter("huge", "equal", json!(u64::MAX)), 1),
        (filter("huge", "more_than", json!(0.5)), 2),
        (filter("huge", "less_than", json!(1e300)), 2),
        (filter("single", "equal", json!(0.1)), 1),
        (filter("single", "more_than", json!(0.1)), 1),
        (filter("real", "at_least", json!(0)), 2),
        (filter("real", "less_than", json!(0)), 0),
        (filter("price", "equal", json!(10.5)), 1),
        (filter("day", "equal", json!("2020-02-29")), 1),
        (filter("day", "less_than", json!("1970-01-01")), 1),
        (filter("moment", "equal", json!("2020-02-29T11:11:12.5+01:00")), 1),
        (filter("moment", "at_least", json!("2020-02-29")), 1),
        (filter("local", "more_than", json!("1970-01-01T00:00:00")), 1),
        (filter("text", "contains", json!("äRG")), 1),
        (filter("text", "equal", json!("ärger")), 0),
        (json!({ "column": "text", "is": "empty" }), 1),
        (json!({ "column": "real", "is": "empty" }), 1),
        (json!({ "column": "flag", "is": "not_empty" }), 2),
    ];
    for (asked, expected) in cases {
        let rows = odd.rows(json!({ "filters": [asked.clone()] })).await.unwrap();
        assert_eq!(rows.fitting, expected, "{asked}");
        assert_eq!(rows.rows.len() as u64, expected, "{asked}");
    }
}

#[tokio::test]
async fn empty_values_come_last_and_are_left_out_of_summaries() {
    let odd = odd();
    for (descending, expected) in [
        (false, json!([[1], [u64::MAX], [null]])),
        (true, json!([[u64::MAX], [1], [null]])),
    ] {
        let sort = json!({ "column": "huge", "descending": descending });
        let rows = odd.rows(json!({ "columns": ["huge"], "sort": sort })).await.unwrap();
        assert_eq!(json!(rows.rows), expected);
    }
    let of = |of: &str, column: &str| json!({ "of": of, "column": column });
    let answer = odd
        .summary(json!({ "summaries": [
            of("count", "text"), of("sum", "huge"), of("mean", "single"), of("sum", "real"), of("min", "real"),
            of("max", "day"), of("min", "moment"),
        ] }))
        .await
        .unwrap();
    let expected = json!([
        2,
        "18446744073709551616",
        (f64::from(0.1f32) + 2.5) / 2.0,
        "Infinity",
        0.0,
        "2020-02-29",
        "1970-01-01T00:00:00Z",
    ]);
    assert_eq!(json!(answer.groups[0].summaries), expected);
}

#[tokio::test]
async fn small_numbers_are_not_lost_beside_large_ones() {
    let values: ArrayRef = Arc::new(Float64Array::from(vec![1e16, 1.0, 1.0, -1e16]));
    let table = write(vec![("n", values)], 2);
    let answer = table
        .summary(json!({ "summaries": [{ "of": "sum", "column": "n" }] }))
        .await
        .unwrap();
    assert_eq!(answer.groups[0].summaries, [json!(2.0)]);
}

#[tokio::test]
async fn a_question_that_does_not_fit_says_where() {
    let odd = odd();
    let many = |value: Value, count: usize| json!(vec![value; count]);
    let flag = json!({ "column": "flag", "is": "not_empty" });
    for (asked, field) in [
        (json!({ "columns": ["flag", "nothing"] }), "columns.1"),
        // It is there, but nobody can ask about it.
        (json!({ "columns": ["list"] }), "columns.0"),
        (json!({ "columns": many(json!("flag"), 21) }), "columns"),
        (json!({ "sort": { "column": "nothing" } }), "sort.column"),
        (json!({ "limit": 0 }), "limit"),
        (json!({ "limit": 101 }), "limit"),
        (json!({ "filters": many(flag, 21) }), "filters"),
        (
            json!({ "filters": [filter("nothing", "equal", json!(1))] }),
            "filters.0.column",
        ),
        (
            json!({ "filters": [filter("flag", "equal", json!("yes"))] }),
            "filters.0.value",
        ),
        (
            json!({ "filters": [filter("huge", "equal", json!("1"))] }),
            "filters.0.value",
        ),
        (
            json!({ "filters": [filter("day", "equal", json!("someday"))] }),
            "filters.0.value",
        ),
        (
            json!({ "filters": [{ "column": "huge", "is": "equal" }] }),
            "filters.0.value",
        ),
        (
            json!({ "filters": [filter("huge", "contains", json!("1"))] }),
            "filters.0.value",
        ),
        (
            json!({ "filters": [filter("huge", "one_of", json!([]))] }),
            "filters.0.value",
        ),
        (
            json!({ "filters": [filter("huge", "one_of", many(json!(1), 101))] }),
            "filters.0.value",
        ),
        (
            json!({ "filters": [filter("huge", "empty", json!(1))] }),
            "filters.0.value",
        ),
    ] {
        assert_eq!(refusal(odd.rows(asked.clone()).await).0, field, "{asked}");
    }
    let sum = json!({ "of": "sum", "column": "text" });
    for (asked, field) in [
        (json!({ "group_by": ["nothing"] }), "group_by.0"),
        (json!({ "group_by": many(json!("flag"), 4) }), "group_by"),
        (json!({ "summaries": [sum] }), "summaries.0.column"),
        (
            json!({ "summaries": many(json!({ "of": "count", "column": "flag" }), 11) }),
            "summaries",
        ),
        (json!({ "limit": 101 }), "limit"),
    ] {
        assert_eq!(refusal(odd.summary(asked.clone()).await).0, field, "{asked}");
    }
}

/// Otherwise a misspelled filter would count every row.
#[test]
fn an_unknown_word_is_an_error() {
    for asked in [
        json!({ "filter": [] }),
        json!({ "filters": [{ "column": "a", "is": "like", "value": "b" }] }),
        json!({ "filters": [{ "column": "a", "equal": "b" }] }),
    ] {
        assert!(serde_json::from_value::<RowsAsked>(asked.clone()).is_err(), "{asked}");
        assert!(
            serde_json::from_value::<SummaryAsked>(asked.clone()).is_err(),
            "{asked}"
        );
    }
}

#[tokio::test]
async fn too_much_to_remember_is_refused() {
    let numbers: ArrayRef = Arc::new(Int64Array::from_iter_values(0..5001));
    let long = "x".repeat(1001);
    let texts: ArrayRef = Arc::new(StringArray::from_iter_values((0..5001).map(|_| &long)));
    let table = write(vec![("number", numbers), ("text", texts)], 1000);

    let (field, message) = refusal(table.summary(json!({ "group_by": ["number"] })).await);
    assert_eq!(field, "group_by");
    assert!(message.contains("5000"), "{message}");
    let below = filter("number", "less_than", json!(5000));
    let answer = table
        .summary(json!({ "group_by": ["number"], "filters": [below] }))
        .await
        .unwrap();
    assert_eq!((answer.group_count, answer.groups.len()), (5000, 20));

    assert_eq!(
        refusal(table.summary(json!({ "group_by": ["text"] })).await).0,
        "group_by.0"
    );
    let longest = json!({ "summaries": [{ "of": "max", "column": "text" }] });
    assert_eq!(refusal(table.summary(longest).await).0, "summaries.0.column");
    assert_eq!(
        refusal(table.rows(json!({ "sort": { "column": "text" } })).await).0,
        "sort.column"
    );
}
