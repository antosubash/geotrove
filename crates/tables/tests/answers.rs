//! The answers about the test files are those that GDAL gives in SQL.

mod support;

use geotrove_tables::TableError;
use serde_json::{Value, json};
use std::sync::Arc;

use arrow_array::{ArrayRef, Int64Array};
use support::{Written, assert_close, by_name, filter, refusal, sql, table_of, write};

const COUNTRIES: &str = "countries.shp.zip";
const STATIONS: &str = "weather-stations.csv";

#[test]
fn every_filter_finds_what_sql_finds() {
    let countries = table_of(COUNTRIES, None);
    let cases = [
        (filter("CONTINENT", "equal", json!("Africa")), "CONTINENT = 'Africa'"),
        (
            filter("CONTINENT", "not_equal", json!("Africa")),
            "CONTINENT <> 'Africa'",
        ),
        (filter("POP_EST", "less_than", json!(5_000_000)), "POP_EST < 5000000"),
        (filter("POP_EST", "at_most", json!(140)), "POP_EST <= 140"),
        (filter("POP_EST", "more_than", json!(1e8)), "POP_EST > 100000000"),
        (filter("GDP_MD", "at_least", json!(1000.5)), "GDP_MD >= 1000.5"),
        (filter("GDP_MD", "equal", json!(1000.5)), "GDP_MD = 1000.5"),
        (
            filter("ISO_A3", "one_of", json!(["AUT", "KEN", "no such"])),
            "ISO_A3 IN ('AUT', 'KEN', 'no such')",
        ),
        (filter("NAME", "contains", json!("GUI")), "lower(NAME) LIKE '%gui%'"),
        // The plus keeps GDAL from comparing texts itself, which ignores upper and lower case.
        (filter("NAME", "more_than", json!("T")), "+NAME > 'T'"),
        (json!({ "column": "NAME_AR", "is": "empty" }), "NAME_AR IS NULL"),
        (json!({ "column": "NAME", "is": "not_empty" }), "NAME IS NOT NULL"),
    ];
    for (asked, condition) in cases {
        let query =
            format!("SELECT NAME, POP_EST, GDP_MD FROM ne_110m_admin_0_countries WHERE {condition} ORDER BY rowid");
        let expected = sql(COUNTRIES, &query);
        let asked = json!({ "filters": [asked], "columns": ["NAME", "POP_EST", "GDP_MD"], "limit": 100 });
        let rows = countries.rows(asked).unwrap();
        assert_eq!(rows.fitting, expected.len() as u64, "{condition}");
        let expected: Vec<Value> = expected.into_iter().take(100).collect();
        assert_eq!(by_name(&rows), expected, "{condition}");
    }
}

#[test]
fn sorted_rows_come_as_from_sql() {
    let stations = table_of(STATIONS, None);
    for (descending, order) in [(true, "DESC"), (false, "ASC")] {
        let query = format!(
            "SELECT \"STATION NAME\", \"ELEV(M)\", BEGIN FROM \"weather-stations\" WHERE CTRY = 'AU' AND \"ELEV(M)\" IS NOT NULL \
             ORDER BY \"ELEV(M)\" {order}, rowid LIMIT 30"
        );
        let expected = sql(STATIONS, &query);
        let rows = stations
            .rows(json!({
                "filters": [filter("CTRY", "equal", json!("AU"))],
                "columns": ["STATION NAME", "ELEV(M)", "BEGIN"],
                "sort": { "column": "ELEV(M)", "descending": descending },
                "limit": 30,
            }))
            .unwrap();
        assert_eq!(rows.rows.len(), 30);
        assert_eq!(by_name(&rows), expected, "{order}");
    }
}

#[test]
fn without_a_question_the_first_rows_come() {
    let countries = table_of(COUNTRIES, None);
    let rows = countries.rows(json!({})).unwrap();
    assert_eq!((rows.fitting, rows.rows.len(), rows.columns.len()), (177, 20, 20));
    assert_eq!(rows.columns[0], json!({ "name": "featurecla", "type": "text" }));

    let named = countries.rows(json!({ "columns": ["NAME"], "limit": 100 })).unwrap();
    let expected = sql(COUNTRIES, "SELECT NAME FROM ne_110m_admin_0_countries LIMIT 100");
    assert_eq!(by_name(&named), expected);
}

/// Asks for groups of countries, and compares them with those of a query that names its results a to e.
fn assert_groups(countries: &Written, asked: Value, query: &str) {
    let expected = sql(COUNTRIES, query);
    let answer = countries.summary(asked).unwrap();
    assert_eq!(answer.group_count, expected.len(), "{query}");
    for (group, row) in answer.groups.iter().zip(&expected) {
        assert_eq!(group.values, [row["g"].clone()], "{query}");
        assert_eq!(json!(group.rows), row["n"], "{query}");
        for (value, name) in group.summaries.iter().zip(["a", "b", "c", "d", "e"]) {
            assert_close(value, &row[name]);
        }
    }
}

#[test]
fn summaries_are_those_of_sql() {
    let countries = table_of(COUNTRIES, None);
    let summaries =
        |column: &str| ["sum", "mean", "min", "max", "count"].map(|of| json!({ "of": of, "column": column }));
    for column in ["POP_EST", "GDP_MD"] {
        let results = format!("sum({column}) a, avg({column}) b, min({column}) c, max({column}) d, count({column}) e");
        for (lowest_first, order) in [(false, "DESC"), (true, "ASC")] {
            let query = format!(
                "SELECT CONTINENT g, count(*) n, {results} FROM ne_110m_admin_0_countries \
                 GROUP BY CONTINENT ORDER BY a {order}, g"
            );
            let asked = json!({
                "group_by": ["CONTINENT"], "summaries": summaries(column), "lowest_first": lowest_first,
            });
            assert_groups(&countries, asked, &query);
        }
    }
    let asked = json!({
        "group_by": ["SUBREGION"],
        "filters": [filter("POP_EST", "more_than", json!(1_000_000))],
        "summaries": [{ "of": "max", "column": "NAME" }],
        "limit": 100,
    });
    let query = "SELECT SUBREGION g, count(*) n, max(NAME) a FROM ne_110m_admin_0_countries \
                 WHERE POP_EST > 1000000 GROUP BY SUBREGION ORDER BY a DESC, g";
    assert_groups(&countries, asked, query);
    let asked = json!({ "group_by": ["CONTINENT"] });
    let query = "SELECT CONTINENT g, count(*) n FROM ne_110m_admin_0_countries GROUP BY g ORDER BY n DESC, g";
    assert_groups(&countries, asked, query);
}

#[test]
fn all_rows_can_be_summed_up_together() {
    let countries = table_of(COUNTRIES, None);
    let everything = countries.summary(json!({})).unwrap();
    assert_eq!((everything.fitting, everything.group_count), (177, 1));
    assert_eq!(everything.groups[0].rows, 177);

    let nothing = countries
        .summary(json!({
            "filters": [filter("NAME", "equal", json!("Atlantis"))],
            "summaries": [{ "of": "sum", "column": "POP_EST" }, { "of": "count", "column": "POP_EST" }],
        }))
        .unwrap();
    assert_eq!((nothing.fitting, nothing.groups[0].rows), (0, 0));
    assert_eq!(nothing.groups[0].summaries, [Value::Null, json!(0)]);
}

#[test]
fn each_of_several_columns_is_one_group() {
    let countries = table_of(COUNTRIES, None);
    let asked = json!({
        "across": { "of": "sum", "columns": ["POP_EST", "GDP_MD"] },
        "filters": [filter("CONTINENT", "equal", json!("Europe"))],
    });
    let answer = countries.summary(asked).unwrap();
    let query = "SELECT count(*) n, sum(POP_EST) a, sum(GDP_MD) b FROM ne_110m_admin_0_countries \
                 WHERE CONTINENT = 'Europe'";
    let expected = &sql(COUNTRIES, query)[0];
    assert_eq!(answer.group_count, 2);
    assert_eq!(json!(answer.fitting), expected["n"]);
    for (group, (name, total)) in answer.groups.iter().zip([("POP_EST", "a"), ("GDP_MD", "b")]) {
        assert_eq!(group.values, [json!(name)]);
        assert_eq!(json!(group.rows), expected["n"]);
        assert_close(&group.summaries[0], &expected[total]);
    }
}

#[test]
fn columns_named_by_whole_numbers_become_numbers() {
    let years: Vec<(&str, ArrayRef)> = vec![
        ("2001", Arc::new(Int64Array::from(vec![Some(1), None]))),
        ("2000", Arc::new(Int64Array::from(vec![5, 7]))),
    ];
    let written = write(years, 10);
    let answer = written
        .summary(json!({ "across": { "of": "max", "columns": ["2000", "2001"] } }))
        .unwrap();
    let found: Vec<_> = answer
        .groups
        .iter()
        .map(|group| (group.values[0].clone(), group.summaries[0].clone()))
        .collect();
    assert_eq!(found, [(json!(2000), json!(7)), (json!(2001), json!(1))]);

    let nothing = written
        .summary(json!({
            "across": { "of": "count", "columns": ["2000"] },
            "filters": [filter("2000", "more_than", json!(100))],
        }))
        .unwrap();
    assert_eq!((nothing.fitting, nothing.group_count, nothing.groups.len()), (0, 0, 0));
}

#[test]
fn a_question_across_columns_takes_no_groups_and_no_unfit_column() {
    let countries = table_of(COUNTRIES, None);
    let across = |columns: Value| json!({ "of": "sum", "columns": columns });
    for (asked, field) in [
        (
            json!({ "across": across(json!(["POP_EST"])), "group_by": ["CONTINENT"] }),
            "group_by",
        ),
        (
            json!({ "across": across(json!(["POP_EST"])), "summaries": [{ "of": "sum", "column": "POP_EST" }] }),
            "summaries",
        ),
        (json!({ "across": across(json!(["POP_EST"])), "limit": 1 }), "limit"),
        (json!({ "across": across(json!([])) }), "across.columns"),
        (
            json!({ "across": across(json!(vec!["POP_EST"; 201])) }),
            "across.columns",
        ),
        (
            json!({ "across": across(json!(["POP_EST", "NAME"])) }),
            "across.columns.1",
        ),
        (json!({ "across": across(json!(["absent"])) }), "across.columns.0"),
    ] {
        assert_eq!(refusal(countries.summary(asked.clone())).0, field, "{asked}");
    }
}

#[test]
fn each_layer_answers_for_itself() {
    let cities = table_of("europe.gpkg", Some("places"));
    let expected = sql(
        "europe.gpkg",
        "SELECT name, pop_max FROM places ORDER BY pop_max DESC LIMIT 5",
    );
    let rows = cities
        .rows(
            json!({ "columns": ["name", "pop_max"], "sort": { "column": "pop_max", "descending": true }, "limit": 5 }),
        )
        .unwrap();
    assert_eq!(by_name(&rows), expected);
}

#[test]
fn a_table_can_be_read_page_by_page() {
    let stations = table_of(STATIONS, None);
    let number = [filter("CTRY", "equal", json!("AU"))];
    let (up, down) = (
        json!({ "column": "ELEV(M)" }),
        json!({ "column": "STATION NAME", "descending": true }),
    );
    for (filters, sort) in [
        (json!([]), Value::Null),
        (json!(number), Value::Null),
        (json!(number), up),
        (json!([]), down),
    ] {
        let page = |skip: u64, limit: usize| {
            let asked = json!({
                "columns": ["STATION NAME", "ELEV(M)"], "filters": filters, "sort": sort, "skip": skip, "limit": limit,
            });
            stations.rows(asked).unwrap()
        };
        let whole = page(0, 100);
        let pages: Vec<_> = [0, 30, 60, 90]
            .into_iter()
            .flat_map(|skip| page(skip, 30).rows)
            .take(100)
            .collect();
        assert_eq!(pages, whole.rows, "{filters} {sort}");
        let last = page(whole.fitting - 1, 30);
        assert_eq!((last.rows.len(), last.fitting), (1, whole.fitting));
        assert!(page(whole.fitting, 30).rows.is_empty());
    }
    let without_order = stations.rows(json!({ "skip": u64::MAX, "limit": 100 })).unwrap();
    assert!(without_order.rows.is_empty());
    let refused = stations.rows(json!({ "sort": { "column": "CTRY" }, "skip": 1001 }));
    assert!(matches!(refused, Err(TableError::Refused { field, .. }) if field == "skip"));
}

#[test]
fn a_wide_table_can_be_read_in_parts() {
    let countries = table_of(COUNTRIES, None);
    let part = |skip: usize| countries.rows(json!({ "skip_columns": skip, "limit": 1 })).unwrap();
    let whole = countries.open().unwrap();
    let names: Vec<Value> = whole.columns().iter().map(|column| json!(column.name)).collect();
    let mut seen = Vec::new();
    for skip in (0..names.len()).step_by(20) {
        assert_eq!(part(skip).column_count, names.len());
        seen.extend(part(skip).columns.iter().map(|column| column["name"].clone()));
    }
    assert_eq!(seen, names);
    assert!(part(names.len()).columns.is_empty());
}
