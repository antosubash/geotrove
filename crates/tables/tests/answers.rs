//! The answers about the test files are those that GDAL gives in SQL.

mod support;

use serde_json::{Value, json};
use support::{Written, assert_close, by_name, filter, sql, table_of};

const COUNTRIES: &str = "countries.shp.zip";
const STATIONS: &str = "weather-stations.csv";

#[tokio::test]
async fn every_filter_finds_what_sql_finds() {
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
        let rows = countries.rows(asked).await.unwrap();
        assert_eq!(rows.fitting, expected.len() as u64, "{condition}");
        let expected: Vec<Value> = expected.into_iter().take(100).collect();
        assert_eq!(by_name(&rows), expected, "{condition}");
    }
}

#[tokio::test]
async fn sorted_rows_come_as_from_sql() {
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
            .await
            .unwrap();
        assert_eq!(rows.rows.len(), 30);
        assert_eq!(by_name(&rows), expected, "{order}");
    }
}

#[tokio::test]
async fn without_a_question_the_first_rows_come() {
    let countries = table_of(COUNTRIES, None);
    let rows = countries.rows(json!({})).await.unwrap();
    assert_eq!((rows.fitting, rows.rows.len(), rows.columns.len()), (177, 20, 20));
    assert_eq!(rows.columns[0], json!({ "name": "featurecla", "type": "text" }));

    let named = countries
        .rows(json!({ "columns": ["NAME"], "limit": 100 }))
        .await
        .unwrap();
    let expected = sql(COUNTRIES, "SELECT NAME FROM ne_110m_admin_0_countries LIMIT 100");
    assert_eq!(by_name(&named), expected);
}

/// Asks for groups of countries, and compares them with those of a query that names its results a to e.
async fn assert_groups(countries: &Written, asked: Value, query: &str) {
    let expected = sql(COUNTRIES, query);
    let answer = countries.summary(asked).await.unwrap();
    assert_eq!(answer.group_count, expected.len(), "{query}");
    for (group, row) in answer.groups.iter().zip(&expected) {
        assert_eq!(group.values, [row["g"].clone()], "{query}");
        assert_eq!(json!(group.rows), row["n"], "{query}");
        for (value, name) in group.summaries.iter().zip(["a", "b", "c", "d", "e"]) {
            assert_close(value, &row[name]);
        }
    }
}

#[tokio::test]
async fn summaries_are_those_of_sql() {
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
            assert_groups(&countries, asked, &query).await;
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
    assert_groups(&countries, asked, query).await;
    let asked = json!({ "group_by": ["CONTINENT"] });
    let query = "SELECT CONTINENT g, count(*) n FROM ne_110m_admin_0_countries GROUP BY g ORDER BY n DESC, g";
    assert_groups(&countries, asked, query).await;
}

#[tokio::test]
async fn all_rows_can_be_summed_up_together() {
    let countries = table_of(COUNTRIES, None);
    let everything = countries.summary(json!({})).await.unwrap();
    assert_eq!((everything.fitting, everything.group_count), (177, 1));
    assert_eq!(everything.groups[0].rows, 177);

    let nothing = countries
        .summary(json!({
            "filters": [filter("NAME", "equal", json!("Atlantis"))],
            "summaries": [{ "of": "sum", "column": "POP_EST" }, { "of": "count", "column": "POP_EST" }],
        }))
        .await
        .unwrap();
    assert_eq!((nothing.fitting, nothing.groups[0].rows), (0, 0));
    assert_eq!(nothing.groups[0].summaries, [Value::Null, json!(0)]);
}

#[tokio::test]
async fn each_layer_answers_for_itself() {
    let cities = table_of("europe.gpkg", Some("places"));
    let expected = sql(
        "europe.gpkg",
        "SELECT name, pop_max FROM places ORDER BY pop_max DESC LIMIT 5",
    );
    let rows = cities
        .rows(
            json!({ "columns": ["name", "pop_max"], "sort": { "column": "pop_max", "descending": true }, "limit": 5 }),
        )
        .await
        .unwrap();
    assert_eq!(by_name(&rows), expected);
}
