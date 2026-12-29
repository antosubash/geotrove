//! SQLite lets a column of a GeoPackage hold what its type does not. GDAL then reads another value, such as a negative
//! number for one that is too large, without saying so. So such a file is refused.

use serde::Deserialize;
use serde_json::Value;

use crate::formats::Format;
use crate::job::{Failure, Tools};
use crate::vector::quoted;

/// Every whole number up to this one has a `Real` of its own.
const EXACT: i64 = 1 << 53;

/// The most columns that one query looks at.
const AT_ONCE: usize = 200;

/// The query is one argument of a command, which Linux limits to 128 kB, and long names take room.
const LONGEST_QUERY: usize = 60_000;

/// A column, with its name, type and subtype as GDAL names them.
pub struct Column<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub sub_type: Option<&'a str>,
}

/// Looks at every value of these columns, also in rows without a shape.
pub fn check(
    tools: &Tools,
    format: Format,
    path: &str,
    config: &[&str],
    layer: &str,
    columns: &[Column],
) -> Result<(), Failure> {
    let mut checked = Vec::new();
    let mut length = 0;
    for (number, column) in columns.iter().enumerate() {
        // Each name stands once, under a short one that the tests can repeat.
        let alias = format!("v{number}");
        let Some(test) = misfits(column, &alias) else {
            continue;
        };
        let source = format!("{} AS {alias}", quoted(column.name));
        let result = format!("max({test}) AS c{number}");
        let added = source.len() + result.len();
        if checked.len() == AT_ONCE || length + added > LONGEST_QUERY && !checked.is_empty() {
            ask(tools, format, path, config, layer, &checked)?;
            checked.clear();
            length = 0;
        }
        length += added;
        checked.push(Checked {
            name: column.name,
            number,
            source,
            result,
        });
    }
    if checked.is_empty() {
        return Ok(());
    }
    ask(tools, format, path, config, layer, &checked)
}

struct Checked<'a> {
    name: &'a str,
    number: usize,
    /// The column, and the test of it.
    source: String,
    result: String,
}

fn ask(
    tools: &Tools,
    format: Format,
    path: &str,
    config: &[&str],
    layer: &str,
    checked: &[Checked],
) -> Result<(), Failure> {
    let results: Vec<&str> = checked.iter().map(|column| column.result.as_str()).collect();
    let sources: Vec<&str> = checked.iter().map(|column| column.source.as_str()).collect();
    let sql = format!(
        "SELECT {} FROM (SELECT {} FROM {})",
        results.join(", "),
        sources.join(", "),
        quoted(layer)
    );
    let args = [
        &["-ro", "-json", "-features"],
        config,
        format.open_options(),
        &["-sql", &sql, path],
    ]
    .concat();
    let finished = tools.gdal(&[format.driver()], "ogrinfo", &args)?;
    let found = finished.json::<Found>().filter(|_| finished.code == 0);
    let found = found.and_then(|found| found.layers.into_iter().next()?.features.into_iter().next());
    let found = found.ok_or_else(|| format.damaged())?.properties;
    match checked.iter().find(|column| found[format!("c{}", column.number)] == 1) {
        Some(Checked { name, .. }) => Err(Failure::refused(format!(
            "This file has a value in the column “{name}” that does not fit the type of the column"
        ))),
        None => Ok(()),
    }
}

/// What SQL finds true for a value that GDAL would change. A number too large for `SMALLINT` or `FLOAT` is not one,
/// because the copies are made with wider types and keep it. Dates and times that cannot be read are not tested here,
/// because GDAL warns about them.
fn misfits(column: &Column, name: &str) -> Option<String> {
    let whole = format!("typeof({name}) <> 'integer'");
    let outside = |low: i64, high: i64| format!("{whole} OR {name} NOT BETWEEN {low} AND {high}");
    let number = format!("typeof({name}) NOT IN ('integer', 'real')");
    let test = match (column.kind, column.sub_type) {
        ("Integer", Some("Boolean")) => outside(0, 1),
        ("Integer", _) => outside(i32::MIN.into(), i32::MAX.into()),
        ("Integer64", _) => whole,
        // A whole number beyond 2^53, such as a long identifier, loses its last digits.
        ("Real", _) => format!("{number} OR typeof({name}) = 'integer' AND {name} NOT BETWEEN -{EXACT} AND {EXACT}"),
        ("String", _) => format!("typeof({name}) = 'blob' OR {}", cut(name)),
        // GDAL leaves the time out of the table. Midnight loses nothing, unless it names a zone, which is rare.
        ("Date", _) => format!("{name} GLOB '*[0-9][T ]*[1-9]*'"),
        _ => return None,
    };
    Some(format!("{name} IS NOT NULL AND ({test})"))
}

/// Whether GDAL would end a text at a NUL that has more than NULs after it. The first test is on the letters, because
/// the bytes of a UTF-16 database hold zeros between them. In such a database, padding with NULs is refused too.
fn cut(name: &str) -> String {
    let bytes = format!("CAST({name} AS BLOB)");
    let at = format!("instr({bytes}, x'00')");
    format!(
        "typeof({name}) = 'text' AND instr({name}, char(0)) > 0 \
         AND substr({bytes}, {at}) <> zeroblob(length({bytes}) - {at} + 1)"
    )
}

#[derive(Deserialize)]
struct Found {
    layers: Vec<Counted>,
}

#[derive(Deserialize)]
struct Counted {
    features: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    properties: Value,
}
