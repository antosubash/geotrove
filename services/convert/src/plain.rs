//! A CSV or Parquet file without places, which becomes a table: no map and no shapes, only its rows. Our own
//! reader writes them, and neither GDAL nor tippecanoe runs.

use std::io;

use serde_json::{Value, json};

use crate::formats::{self, Format};
use crate::job::{Failure, Tools};
use crate::reader::{self, Measure, Table};
use crate::table;

/// The name of the one layer, as a map of such a file has it too.
const LAYER: &str = "source";

pub struct Plan {
    format: Format,
    /// The room that the table may take.
    pub bytes: u64,
}

/// `None` if the file has places, and so becomes a map.
pub fn plan(tools: &Tools, format: Format) -> Result<Option<Plan>, Failure> {
    let command = match format {
        Format::Csv => reader::CSV_SIZE,
        _ => reader::PARQUET_SIZE,
    };
    let found: Measure = tools.read(format, &[command, &format!("/source/{}", format.source())])?;
    // Coordinate columns of which no row holds degrees are not places, but a file without rows says nothing.
    let has_places = found.placed.is_some_and(|placed| placed > 0 || found.rows == 0);

    Ok((!has_places).then(|| Plan {
        format,
        bytes: found
            .bytes
            .saturating_mul(2)
            .saturating_add(found.rows.saturating_mul(found.columns).saturating_mul(10))
            .saturating_add(found.names),
    }))
}

pub fn convert(tools: &Tools, plan: &Plan) -> Result<Value, Failure> {
    let command = match plan.format {
        Format::Csv => reader::CSV_PLAIN,
        _ => reader::PARQUET_PLAIN,
    };
    let source = format!("/source/{}", plan.format.source());
    let output = table::name(0);
    let found: Table = tools.read(plan.format, &[command, &source, &output])?;
    if !tools.has_output(&output)? {
        return Err(io::Error::other("the output is not a plain file").into());
    }

    // For the owner to choose from, if these are places after all.
    let mut names: Vec<String> = found.columns.iter().map(|(name, _)| name.clone()).collect();
    formats::keep_choosable(&mut names);
    let columns: Vec<Value> = found
        .columns
        .iter()
        .map(|(name, kind)| {
            // As GDAL names it in the facts of a map.
            let kind = if kind == "Integer(Boolean)" { "Boolean" } else { kind };
            json!({ "name": name, "type": kind })
        })
        .collect();

    Ok(json!({
        "kind": "table",
        "layers": [{ "name": LAYER, "source": { "rows": found.rows, "columns": columns } }],
        "columns": names,
    }))
}
