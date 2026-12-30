//! An Excel or OpenDocument spreadsheet becomes one table for each of its sheets. The files are written here,
//! as the small parts that a spreadsheet program puts into one.

mod support;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use arrow_array::{Array, ArrayRef, BooleanArray, Date32Array, Float64Array, Int64Array, StringArray};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use serde_json::{Value, json};
use support::{Attempt, Converter};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn zipped(name: &str, parts: &[(&str, String)]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("spreadsheets");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for (part, content) in parts {
        zip.start_file(*part, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

/// A sheet: its name, whether it is hidden, and the XML of its rows.
type Sheet<'a> = (&'a str, bool, String);

/// An Excel workbook. Style 1 shows a number as a date, style 2 as a date with a time, style 3 as minutes and seconds.
fn xlsx(name: &str, sheets: &[Sheet]) -> PathBuf {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let relations = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let listed: String = sheets
        .iter()
        .enumerate()
        .map(|(number, (sheet, hidden, _))| {
            let state = if *hidden { r#" state="hidden""# } else { "" };
            let id = number + 1;
            format!(r#"<sheet name="{sheet}" sheetId="{id}" r:id="rId{id}"{state}/>"#)
        })
        .collect();
    let targets: String = (1..=sheets.len())
        .map(|id| {
            format!(r#"<Relationship Id="rId{id}" Type="{relations}/worksheet" Target="worksheets/sheet{id}.xml"/>"#)
        })
        .collect();
    let mut parts = vec![
        (
            "_rels/.rels".to_owned(),
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{relations}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml".to_owned(),
            format!(r#"<workbook xmlns="{main}" xmlns:r="{relations}"><sheets>{listed}</sheets></workbook>"#),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_owned(),
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{targets}</Relationships>"#
            ),
        ),
        (
            "xl/styles.xml".to_owned(),
            format!(
                r#"<styleSheet xmlns="{main}"><cellXfs count="4"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="22"/><xf numFmtId="47"/></cellXfs></styleSheet>"#
            ),
        ),
    ];
    parts.extend(sheets.iter().enumerate().map(|(number, (_, _, rows))| {
        (
            format!("xl/worksheets/sheet{}.xml", number + 1),
            format!(r#"<worksheet xmlns="{main}"><sheetData>{rows}</sheetData></worksheet>"#),
        )
    }));
    let parts: Vec<(&str, String)> = parts.iter().map(|(part, xml)| (part.as_str(), xml.clone())).collect();
    zipped(name, &parts)
}

fn text(at: &str, value: &str) -> String {
    format!(r#"<c r="{at}" t="inlineStr"><is><t>{value}</t></is></c>"#)
}

fn number(at: &str, value: &str) -> String {
    format!(r#"<c r="{at}"><v>{value}</v></c>"#)
}

fn styled(at: &str, value: &str, style: u8) -> String {
    format!(r#"<c r="{at}" s="{style}"><v>{value}</v></c>"#)
}

fn row(number: u32, cells: &[String]) -> String {
    format!(r#"<row r="{number}">{}</row>"#, cells.concat())
}

/// An OpenDocument spreadsheet with these `table:table` elements.
fn ods(name: &str, tables: &str) -> PathBuf {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body></office:document-content>"#
    );
    zipped(
        name,
        &[
            ("mimetype", "application/vnd.oasis.opendocument.spreadsheet".to_owned()),
            (
                "META-INF/manifest.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>"#.to_owned(),
            ),
            ("content.xml", content),
        ],
    )
}

fn offer(converter: &Converter, path: &Path) -> Attempt {
    let format = path.extension().unwrap().to_str().unwrap();
    let order = json!({"kind": "vector", "format": format, "or_table": true});
    let attempt = converter.hand_over(path, &format!("source.{format}"), &order);
    attempt.go();
    attempt
}

fn column(attempt: &Attempt, table: usize, name: &str) -> ArrayRef {
    let file = File::open(attempt.output(&format!("table-{table}.parquet"))).unwrap();
    let reader = ParquetRecordBatchReaderBuilder::try_new(file).unwrap().build().unwrap();
    let batches: Vec<_> = reader.map(Result::unwrap).collect();
    assert_eq!(batches.len(), 1);
    batches[0].column_by_name(name).expect(name).clone()
}

fn texts(column: &ArrayRef) -> Vec<Option<String>> {
    let column = column.as_any().downcast_ref::<StringArray>().expect("text");
    column.iter().map(|value| value.map(str::to_owned)).collect()
}

fn refused(path: &Path) -> Value {
    let converter = Converter::start();
    let result = offer(&converter, path).result();
    assert_eq!(result["ok"], false, "{result}");
    result["reason"].clone()
}

#[test]
fn each_sheet_becomes_a_table_with_the_types_of_its_cells() {
    let converter = Converter::start();
    let people = [
        row(
            1,
            &[
                text("A1", "code"),
                text("B1", "people"),
                text("C1", "share"),
                text("D1", "counted"),
                text("E1", "open"),
            ],
        ),
        row(
            2,
            &[
                text("A2", "007"),
                number("B2", "5"),
                number("C2", "1.5"),
                styled("D2", "45292", 1),
                r#"<c r="E2" t="b"><v>1</v></c>"#.to_owned(),
            ],
        ),
        // A row without a value is none, and a cell that is left out has no value.
        row(3, &[]),
        row(4, &[text("A4", "012"), number("B4", "7"), number("C4", "2")]),
    ]
    .concat();
    let notes = [
        row(2, &[text("B2", "when"), text("C2", "what")]),
        row(3, &[styled("B3", "45292.5", 2), number("C3", "3")]),
        row(4, &[styled("B4", "45293", 2), text("C4", "three")]),
    ]
    .concat();
    let path = xlsx(
        "census.xlsx",
        &[
            ("People", false, people),
            ("Empty", false, String::new()),
            ("Notes", false, notes),
        ],
    );
    let attempt = offer(&converter, &path);
    let meta = attempt.meta();

    assert_eq!(meta["kind"], "table");
    assert_eq!(
        meta["layers"],
        json!([
            {"name": "People", "source": {"rows": 2, "columns": [
                {"name": "code", "type": "String"},
                {"name": "people", "type": "Integer64"},
                {"name": "share", "type": "Real"},
                {"name": "counted", "type": "Date"},
                {"name": "open", "type": "Boolean"},
            ]}},
            // The table begins at the first cell with a value.
            {"name": "Notes", "source": {"rows": 2, "columns": [
                {"name": "when", "type": "DateTime"},
                {"name": "what", "type": "String"},
            ]}},
        ])
    );
    assert_eq!(
        texts(&column(&attempt, 0, "code")),
        [Some("007".into()), Some("012".into())]
    );
    let people = column(&attempt, 0, "people");
    assert_eq!(people.as_any().downcast_ref::<Int64Array>().unwrap().values(), &[5, 7]);
    let share = column(&attempt, 0, "share");
    assert_eq!(
        share.as_any().downcast_ref::<Float64Array>().unwrap().values(),
        &[1.5, 2.0]
    );
    let counted = column(&attempt, 0, "counted");
    let counted = counted.as_any().downcast_ref::<Date32Array>().unwrap();
    // 1 January 2024, as days since 1970.
    assert_eq!((counted.value(0), counted.is_null(1)), (19723, true));
    let open = column(&attempt, 0, "open");
    assert!(open.as_any().downcast_ref::<BooleanArray>().unwrap().value(0));
    assert_eq!(
        texts(&column(&attempt, 1, "what")),
        [Some("3".into()), Some("three".into())]
    );
    assert!(!attempt.has("work/table-2.parquet"));
    assert!(!attempt.has("work/vector.pmtiles"));
}

#[test]
fn a_hidden_sheet_is_left_out() {
    let converter = Converter::start();
    let rows = row(1, &[text("A1", "name")]) + &row(2, &[text("A2", "Krems")]);
    let path = xlsx(
        "hidden.xlsx",
        &[("Shown", false, rows.clone()), ("Working", true, rows)],
    );
    let meta = offer(&converter, &path).meta();

    assert_eq!(meta["layers"].as_array().unwrap().len(), 1, "{meta}");
    assert_eq!(meta["layers"][0]["name"], "Shown");
}

#[test]
fn names_that_are_missing_or_twice_are_made_up() {
    let converter = Converter::start();
    let rows = row(1, &[text("A1", "name"), text("B1", "name")])
        + &row(2, &[text("A2", "a"), text("B2", "b"), text("C2", "c")]);
    let meta = offer(&converter, &xlsx("names.xlsx", &[("s", false, rows)])).meta();

    let names: Vec<&str> = meta["layers"][0]["source"]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["name", "name_2", "field_3"]);
}

/// A title and a note above the table are common. They are one cell each, and the names of the columns are more.
#[test]
fn a_title_above_the_names_of_the_columns_is_passed_over() {
    let converter = Converter::start();
    let titled = [
        row(1, &[text("A1", "Census of 2024")]),
        row(2, &[text("A2", "All numbers are estimates")]),
        row(4, &[text("A4", "town"), text("B4", "people"), text("C4", "state")]),
        row(5, &[text("A5", "Krems"), number("B5", "25000"), text("C5", "NOE")]),
    ]
    .concat();
    let list = row(1, &[text("A1", "town")]) + &row(2, &[text("A2", "Krems")]) + &row(3, &[text("A3", "Stein")]);
    let path = xlsx("titled.xlsx", &[("Titled", false, titled), ("List", false, list)]);
    let meta = offer(&converter, &path).meta();

    assert_eq!(
        meta["layers"],
        json!([
            {"name": "Titled", "source": {"rows": 1, "columns": [
                {"name": "town", "type": "String"},
                {"name": "people", "type": "Integer64"},
                {"name": "state", "type": "String"},
            ]}},
            // A single column has nothing but single cells, so its first names it.
            {"name": "List", "source": {"rows": 2, "columns": [{"name": "town", "type": "String"}]}},
        ])
    );
}

#[test]
fn an_open_document_spreadsheet_is_read_too() {
    let converter = Converter::start();
    let cell = |attributes: &str, shown: &str| {
        format!("<table:table-cell {attributes}><text:p>{shown}</text:p></table:table-cell>")
    };
    let word = |value: &str| cell(r#"office:value-type="string""#, value);
    let rows = [
        [word("town"), word("people"), word("since")].concat(),
        [
            word("Krems"),
            cell(r#"office:value-type="float" office:value="25000""#, "25000"),
            cell(r#"office:value-type="date" office:date-value="1305-01-01""#, "1305"),
        ]
        .concat(),
    ]
    .map(|cells| format!("<table:table-row>{cells}</table:table-row>"))
    .concat();
    // As programs write it, with a last row that stands for all the empty ones.
    let empty = r#"<table:table-row table:number-rows-repeated="1048000"><table:table-cell table:number-columns-repeated="16000"/></table:table-row>"#;
    let path = ods(
        "towns.ods",
        &format!(r#"<table:table table:name="Towns">{rows}{empty}</table:table>"#),
    );
    let attempt = offer(&converter, &path);
    let meta = attempt.meta();

    assert_eq!(
        meta["layers"],
        json!([{"name": "Towns", "source": {"rows": 1, "columns": [
            {"name": "town", "type": "String"},
            {"name": "people", "type": "Integer64"},
            {"name": "since", "type": "Date"},
        ]}}])
    );
    assert_eq!(texts(&column(&attempt, 0, "town")), [Some("Krems".into())]);
}

#[test]
fn what_cannot_be_read_says_why() {
    let damaged = "This file is damaged or is not an Excel spreadsheet";
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("spreadsheets");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("text.xlsx");
    fs::write(&path, "no spreadsheet").unwrap();
    assert_eq!(refused(&path), damaged);

    let empty = xlsx("nothing.xlsx", &[("Sheet1", false, String::new())]);
    assert_eq!(refused(&empty), "This spreadsheet has no data");

    let many: Vec<(String, bool, String)> = (0..101)
        .map(|number| (format!("s{number}"), false, row(1, &[text("A1", "name")])))
        .collect();
    let many: Vec<Sheet> = many
        .iter()
        .map(|(name, hidden, rows)| (name.as_str(), *hidden, rows.clone()))
        .collect();
    assert_eq!(
        refused(&xlsx("many.xlsx", &many)),
        "This spreadsheet has more than 100 sheets"
    );

    let wide = row(1, &[text("A1", "a"), text("CZZ1", "b")]);
    assert_eq!(
        refused(&xlsx("wide.xlsx", &[("s", false, wide)])),
        "This file has too many columns"
    );
}

/// Cells that only look like a title above names are rows of the table, and none of them is left out.
#[test]
fn rows_that_may_be_data_are_never_taken_for_a_title() {
    let converter = Converter::start();
    let words = |number: u32, values: &[&str]| {
        let cells: Vec<String> = ["A", "B", "C"]
            .iter()
            .zip(values)
            .map(|(column, value)| text(&format!("{column}{number}"), value))
            .collect();
        row(number, &cells)
    };
    // A list with a note beside one of its entries.
    let note =
        words(1, &["species"]) + &words(2, &["oak"]) + &words(3, &["fir", "checked", "twice"]) + &words(4, &["yew"]);
    // Only the first column has a name.
    let unnamed = words(1, &["station"])
        + &row(2, &[text("A2", "Krems"), number("B2", "12.3"), text("C2", "north")])
        + &words(3, &["Stein", "13", "south"]);
    let pairs = words(1, &["code"]) + &words(2, &["AT", "Austria"]) + &words(3, &["DE", "Germany"]);
    let path = xlsx(
        "kept.xlsx",
        &[
            ("Note", false, note),
            ("Unnamed", false, unnamed),
            ("Pairs", false, pairs),
        ],
    );
    let meta = offer(&converter, &path).meta();

    let first: Vec<(&str, i64)> = meta["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|layer| {
            let source = &layer["source"];
            (
                source["columns"][0]["name"].as_str().unwrap(),
                source["rows"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(first, [("species", 3), ("station", 2), ("code", 2)]);
}

/// Excel counts a 29 February 1900, which no calendar has. It stays as Excel shows it.
#[test]
fn a_day_that_no_calendar_has_loses_no_row() {
    let converter = Converter::start();
    let rows = row(1, &[text("A1", "when"), text("B1", "what")])
        + &row(2, &[styled("A2", "59", 1), number("B2", "1")])
        + &row(3, &[styled("A3", "60", 1), number("B3", "2")])
        + &row(4, &[styled("A4", "61", 1), number("B4", "3")]);
    let attempt = offer(&converter, &xlsx("leap.xlsx", &[("s", false, rows)]));

    assert_eq!(attempt.meta()["layers"][0]["source"]["rows"], 3);
    assert_eq!(
        texts(&column(&attempt, 0, "when")),
        ["1900-02-28", "1900-02-29", "1900-03-01"].map(|day| Some(day.to_owned()))
    );
}

#[test]
fn fractions_of_a_second_are_kept() {
    let converter = Converter::start();
    // 83.4 and 83.44 seconds, shown as minutes and seconds, and the last moment of a day.
    let rows = row(1, &[text("A1", "lap")])
        + &row(2, &[styled("A2", "0.000965277777777778", 3)])
        + &row(3, &[styled("A3", "0.000965740740740741", 3)])
        + &row(4, &[styled("A4", "0.9999999999", 3)]);
    let attempt = offer(&converter, &xlsx("laps.xlsx", &[("s", false, rows)]));
    attempt.meta();

    assert_eq!(
        texts(&column(&attempt, 0, "lap")),
        ["00:01:23.400", "00:01:23.440", "23:59:59.999"].map(|lap| Some(lap.to_owned()))
    );
}

#[test]
fn a_small_file_that_stands_for_much_is_refused() {
    let shared = "x".repeat(40_000);
    let long = row(1, &[text("A1", "a")]) + &row(2, &[text("A2", &shared)]);
    assert_eq!(
        refused(&xlsx("long.xlsx", &[("s", false, long)])),
        "A cell of this spreadsheet has more text than a spreadsheet program allows"
    );

    // One cell far to the right makes every row as wide.
    let mut wide = row(1, &[text("A1", "a"), text("BXD1", "b")]);
    for number in 2..=120_000 {
        wide += &row(number, &[self::number(&format!("A{number}"), "1")]);
    }
    assert_eq!(
        refused(&xlsx("sparse.xlsx", &[("s", false, wide)])),
        "This spreadsheet has too many cells. Save its sheets as CSV files and upload those"
    );
}

#[test]
fn rows_that_the_reader_would_drop_are_refused() {
    let rows = r#"<table:table-row table:number-rows-repeated="1048700"><table:table-cell office:value-type="float" office:value="1"><text:p>1</text:p></table:table-cell></table:table-row>"#;
    let path = ods(
        "long.ods",
        &format!(r#"<table:table table:name="s">{rows}</table:table>"#),
    );
    assert_eq!(refused(&path), "A sheet of this file has too many rows");
}

#[test]
fn sheets_are_limited_before_they_are_read() {
    let many: Vec<(String, bool, String)> = (0..101)
        .map(|number| (format!("s{number}"), false, String::new()))
        .collect();
    let many: Vec<Sheet> = many
        .iter()
        .map(|(name, hidden, rows)| (name.as_str(), *hidden, rows.clone()))
        .collect();
    assert_eq!(
        refused(&xlsx("empty-many.xlsx", &many)),
        "This spreadsheet has more than 100 sheets"
    );

    let rows = row(1, &[text("A1", "name")]);
    let twice = xlsx("twice.xlsx", &[("s", true, rows.clone()), ("s", false, rows)]);
    assert_eq!(refused(&twice), "This file is damaged or is not an Excel spreadsheet");
}
