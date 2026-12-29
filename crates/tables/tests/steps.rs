//! Groups in their own order, and groups of dates and numbers by steps, as a line in a chart needs them.

mod support;

use std::sync::Arc;

use arrow_array::types::Date32Type;
use arrow_array::{
    ArrayRef, BooleanArray, Date32Array, Decimal128Array, Float32Array, Float64Array, Int64Array,
    TimestampMicrosecondArray,
};
use arrow_cast::parse::Parser;
use arrow_schema::DataType;
use geotrove_tables::{Summaries, SummaryAsked};
use serde_json::{Value, json};
use support::{Written, assert_close, filter, refusal, sql, table_of, write};

const STATIONS: &str = "weather-stations.csv";

/// The value of the first column of each group.
fn firsts(answer: &Summaries) -> Vec<Value> {
    answer.groups.iter().map(|group| group.values[0].clone()).collect()
}

fn stepped(column: &str, step: Value) -> Value {
    json!({ "group_by": [{ "column": column, "step": step }], "in_order": true })
}

/// When each station began, which the file holds as numbers such as 19730101, and how high it stands.
fn beginnings() -> Written {
    let rows = sql(
        STATIONS,
        "SELECT BEGIN, \"ELEV(M)\" h FROM \"weather-stations\" ORDER BY rowid",
    );
    let days = rows.iter().map(|row| {
        let text = row["BEGIN"].to_string();
        Date32Type::parse(&format!("{}-{}-{}", &text[..4], &text[4..6], &text[6..]))
    });
    let heights = rows.iter().map(|row| row["h"].as_f64());
    write(
        vec![
            ("day", Arc::new(days.collect::<Date32Array>())),
            ("height", Arc::new(heights.collect::<Float64Array>())),
        ],
        50,
    )
}

#[test]
fn dates_are_grouped_as_sql_does() {
    let table = beginnings();
    // The file holds days as numbers, so leaving out digits gives the month and the year.
    for (step, start) in [
        ("day", "BEGIN"),
        ("month", "BEGIN / 100 * 100 + 1"),
        ("year", "BEGIN / 10000 * 10000 + 101"),
    ] {
        let expected = sql(
            STATIONS,
            &format!(
                "SELECT {start} g, count(*) n, max(\"ELEV(M)\") a FROM \"weather-stations\" GROUP BY g ORDER BY g LIMIT 100"
            ),
        );
        let mut asked = stepped("day", json!(step));
        asked["summaries"] = json!([{ "of": "max", "column": "height" }]);
        asked["limit"] = json!(100);
        let answer = table.summary(asked).unwrap();
        assert!(expected.len() > 30, "{step}");
        assert_eq!(answer.groups.len(), expected.len(), "{step}");
        for (group, row) in answer.groups.iter().zip(&expected) {
            let day = group.values[0].as_str().unwrap().replace('-', "");
            assert_eq!((day, json!(group.rows)), (row["g"].to_string(), row["n"].clone()));
            assert_close(&group.summaries[0], &row["a"]);
        }
    }
}

#[test]
fn numbers_are_grouped_as_sql_does() {
    let stations = table_of(STATIONS, None);
    for step in [250.0, 0.5] {
        let column = if step > 1.0 { "ELEV(M)" } else { "LAT" };
        let expected = sql(
            STATIONS,
            &format!(
                "SELECT floor(\"{column}\" / {step}) * {step} g, count(*) n FROM \"weather-stations\" \
                 WHERE \"{column}\" IS NOT NULL GROUP BY g ORDER BY g"
            ),
        );
        let mut asked = stepped(column, json!(step));
        asked["filters"] = json!([{ "column": column, "is": "not_empty" }]);
        let answer = stations.summary(asked).unwrap();
        assert!(expected.len() > 4);
        assert_eq!(answer.groups.len(), expected.len());
        for (group, row) in answer.groups.iter().zip(&expected) {
            assert_close(&group.values[0], &row["g"]);
            assert_eq!(json!(group.rows), row["n"]);
        }
    }
}

/// A number that is a step itself starts its own group, although 0.3 / 0.1 is a little less than 3.
#[test]
fn a_number_falls_into_the_group_that_it_starts() {
    let tenths: Vec<f64> = (-20..20).map(|tenth| f64::from(tenth) / 10.0).collect();
    let singles: Vec<f32> = tenths.iter().map(|&tenth| tenth as f32).collect();
    let table = write(
        vec![
            ("double", Arc::new(Float64Array::from(tenths.clone())) as ArrayRef),
            ("single", Arc::new(Float32Array::from(singles))),
        ],
        50,
    );
    for column in ["double", "single"] {
        let answer = table.summary(stepped(column, json!(0.1))).unwrap();
        assert_eq!(
            firsts(&answer),
            tenths.iter().map(|&t| json!(t + 0.0)).collect::<Vec<_>>()
        );
    }
    let answer = table.summary(stepped("double", json!(0.7))).unwrap();
    assert_eq!(json!(firsts(&answer)), json!([-2.1, -1.4, -0.7, 0.0, 0.7, 1.4]));
}

#[test]
fn a_number_just_below_a_step_stays_below_it() {
    let table = write(
        vec![
            (
                "single",
                Arc::new(Float32Array::from(vec![999.99994, 1_000_000.94, 4_999_999.5])) as ArrayRef,
            ),
            (
                "double",
                Arc::new(Float64Array::from(vec![
                    1_700_000_000.000_001,
                    1_700_000_000.000_002,
                    1_700_000_000.000_004,
                ])),
            ),
        ],
        50,
    );
    let answer = table.summary(stepped("single", json!(1))).unwrap();
    assert_eq!(json!(firsts(&answer)), json!([999.0, 1_000_000.0, 4_999_999.0]));
    let answer = table.summary(stepped("double", json!(1e-6))).unwrap();
    assert_eq!(answer.group_count, 3);

    let large = [9_007_199_254_740_990.0, 9_007_199_254_740_991.0];
    let table = write(vec![("large", Arc::new(Float64Array::from(large.to_vec())))], 50);
    assert_eq!(
        json!(firsts(&table.summary(stepped("large", json!(1))).unwrap())),
        json!(large)
    );
}

/// Such values only come from a file that someone made up.
#[test]
fn values_beyond_all_bounds_do_no_harm() {
    let lowest = Decimal128Array::from(vec![Some(i128::MIN), Some(5), None]);
    let table = write(
        vec![
            (
                "lowest",
                Arc::new(lowest.with_data_type(DataType::Decimal128(38, 0))) as ArrayRef,
            ),
            ("day", Arc::new(Date32Array::from(vec![i32::MIN, 0, i32::MAX]))),
        ],
        50,
    );
    assert_eq!(table.summary(stepped("lowest", json!(10))).unwrap().group_count, 3);
    let answer = table.summary(json!({ "group_by": ["day"], "in_order": true })).unwrap();
    assert_eq!(json!(firsts(&answer)), json!(["1970-01-01", null]));
}

#[test]
fn whole_numbers_stay_whole() {
    let price = Decimal128Array::from(vec![Some(-1), Some(0), Some(99), Some(1050), None]);
    let table = write(
        vec![
            (
                "count",
                Arc::new(Int64Array::from(vec![Some(-1), Some(0), Some(9), Some(i64::MAX), None])) as ArrayRef,
            ),
            ("price", Arc::new(price.with_precision_and_scale(10, 2).unwrap())),
        ],
        50,
    );
    let answer = table.summary(stepped("count", json!(10))).unwrap();
    assert_eq!(
        json!(firsts(&answer)),
        json!([-10, 0, 9_223_372_036_854_775_800_i64, null])
    );
    let answer = table.summary(stepped("price", json!(1))).unwrap();
    assert_eq!(json!(firsts(&answer)), json!([-1.0, 0.0, 10.0, null]));
    let answer = table
        .summary(json!({ "group_by": [{ "column": "count", "step": 2.5 }], "in_order": true, "limit": 3 }))
        .unwrap();
    assert_eq!(json!(firsts(&answer)), json!([-2.5, 0.0, 7.5]));
}

#[test]
fn times_are_grouped_by_the_day_that_the_file_says() {
    let hour = 3_600_000_000;
    let times = vec![Some(-hour), Some(0), Some(23 * hour), Some(24 * hour), None];
    let zoned = TimestampMicrosecondArray::from(times.clone()).with_timezone("+00:00");
    let table = write(
        vec![
            ("zoned", Arc::new(zoned) as ArrayRef),
            ("local", Arc::new(TimestampMicrosecondArray::from(times))),
        ],
        50,
    );
    for column in ["zoned", "local"] {
        let answer = table.summary(stepped(column, json!("day"))).unwrap();
        assert_eq!(
            json!(firsts(&answer)),
            json!(["1969-12-31", "1970-01-01", "1970-01-02", null])
        );
        let answer = table.summary(stepped(column, json!("year"))).unwrap();
        assert_eq!(json!(firsts(&answer)), json!(["1969-01-01", "1970-01-01", null]));
    }
}

/// The days of a year fit, and one that the file does not have is not made up.
#[test]
fn groups_in_order_are_all_there() {
    let days: Date32Array = (0..366).filter(|day| day % 7 != 0).rev().map(Some).collect();
    let table = write(vec![("day", Arc::new(days))], 50);
    let answer = table.summary(json!({ "group_by": ["day"], "in_order": true })).unwrap();
    assert_eq!((answer.group_count, answer.groups.len()), (313, 313));
    let found = firsts(&answer);
    assert_eq!(found[..2], [json!("1970-01-02"), json!("1970-01-03")]);
    assert!(found.is_sorted_by_key(|day| day.as_str().unwrap().to_owned()));
}

/// Without this, a line would end too early and nobody would know.
#[test]
fn more_groups_in_order_than_an_answer_holds_are_refused() {
    let days: ArrayRef = Arc::new((0..501).map(Some).collect::<Date32Array>());
    let table = write(vec![("day", days)], 50);
    let (field, message) = refusal(table.summary(stepped("day", json!("day"))));
    assert_eq!(field, "group_by");
    assert!(message.contains("501") && message.contains("larger steps"), "{message}");
    assert_eq!(
        table.summary(stepped("day", json!("month"))).unwrap().groups.len(),
        17,
        "January 1970 to May 1971"
    );
    let mut first = stepped("day", json!("day"));
    first["limit"] = json!(3);
    assert_eq!(table.summary(first.clone()).unwrap().groups.len(), 3);
    first["limit"] = json!(501);
    assert_eq!(refusal(table.summary(first)).0, "limit");
}

#[test]
fn a_step_that_does_not_fit_its_column_is_refused() {
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("flag", Arc::new(BooleanArray::from(vec![true]))),
        ("day", Arc::new(Date32Array::from(vec![1]))),
        ("number", Arc::new(Float64Array::from(vec![1.0]))),
    ];
    let table = write(columns, 50);
    for (column, step) in [
        ("flag", json!("day")),
        ("flag", json!(1)),
        ("day", json!(7)),
        ("number", json!("month")),
        ("number", json!(0)),
        ("number", json!(-1)),
    ] {
        let (field, _) = refusal(table.summary(stepped(column, step.clone())));
        assert_eq!(field, "group_by.0.step", "{column} {step}");
    }
    for wrong in [
        json!([{ "column": "day", "step": "week" }]),
        json!([{ "column": "day", "steps": "day" }]),
    ] {
        assert!(serde_json::from_value::<SummaryAsked>(json!({ "group_by": wrong })).is_err());
    }
    let both = json!({ "group_by": ["day"], "in_order": true, "lowest_first": true });
    assert_eq!(refusal(table.summary(both)).0, "lowest_first");
    // A filter still works beside it.
    let mut asked = stepped("number", json!(1e-320));
    asked["filters"] = json!([filter("number", "equal", json!(1))]);
    assert_eq!(firsts(&table.summary(asked).unwrap()), [json!(1.0)]);
}
