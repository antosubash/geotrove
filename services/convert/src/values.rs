//! SQLite lets a column of a GeoPackage hold what its type does not. GDAL then reads another value, such as a negative
//! number for one that is too large, without saying so. So such a file is refused.

use std::fs;

use serde::Deserialize;
use serde_json::Value;

use crate::formats::Format;
use crate::job::{Failure, Tools};
use crate::table::write_new;
use crate::vector::quoted;

/// SQLite takes this many results in one query with room to spare.
const AT_ONCE: usize = 1000;

/// The query goes into a file, because long column names would not fit on a command line.
const QUERY: &str = "values.sql";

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
    let checked: Vec<(&str, String)> = columns
        .iter()
        .filter_map(|column| Some((column.name, misfits(column)?)))
        .collect();
    for part in checked.chunks(AT_ONCE) {
        let results: Vec<String> = part
            .iter()
            .enumerate()
            .map(|(number, (_, test))| format!("max({test}) AS c{number}"))
            .collect();
        let sql = format!("SELECT {} FROM {}", results.join(", "), quoted(layer));
        write_new(&tools.work().join(QUERY), sql.as_bytes())?;
        let from_file = format!("@{QUERY}");
        let args = [
            &["-ro", "-json", "-features"],
            config,
            format.open_options(),
            &["-sql", &from_file, path],
        ]
        .concat();
        let finished = tools.run("ogrinfo", &args)?;
        let found = finished.json::<Found>().filter(|_| finished.code == 0);
        let found = found.and_then(|found| found.layers.into_iter().next()?.features.into_iter().next());
        let found = found.ok_or_else(|| format.damaged())?.properties;
        for (number, (name, _)) in part.iter().enumerate() {
            if found[format!("c{number}")] == 1 {
                return Err(Failure::refused(format!(
                    "This file has a value in the column “{name}” that does not fit the type of the column"
                )));
            }
        }
        fs::remove_file(tools.work().join(QUERY))?;
    }
    Ok(())
}

/// What SQL finds true for a value that GDAL would change. A number too large for `SMALLINT` or `FLOAT` is not one,
/// because the copies are made with wider types and keep it. Dates and times that cannot be read are not tested here,
/// because GDAL warns about them.
fn misfits(column: &Column) -> Option<String> {
    let name = quoted(column.name);
    let whole = format!("typeof({name}) <> 'integer'");
    let outside = |low: i64, high: i64| format!("{whole} OR {name} NOT BETWEEN {low} AND {high}");
    let number = format!("typeof({name}) NOT IN ('integer', 'real')");
    let test = match (column.kind, column.sub_type) {
        ("Integer", Some("Boolean")) => outside(0, 1),
        ("Integer", _) => outside(i32::MIN.into(), i32::MAX.into()),
        ("Integer64", _) => whole,
        ("Real", _) => number,
        ("String", _) => format!("typeof({name}) = 'blob' OR {}", cut(&name)),
        // GDAL leaves the time out of the table. Midnight loses nothing.
        ("Date", _) => format!("{name} GLOB '????-??-??[T ]*[1-9]*'"),
        _ => return None,
    };
    Some(format!("{name} IS NOT NULL AND ({test})"))
}

/// Whether GDAL would end a text at a NUL that has more than NULs after it.
fn cut(name: &str) -> String {
    let bytes = format!("CAST({name} AS BLOB)");
    let at = format!("instr({bytes}, x'00')");
    format!("typeof({name}) = 'text' AND {at} > 0 AND substr({bytes}, {at}) <> zeroblob(length({bytes}) - {at} + 1)")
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
