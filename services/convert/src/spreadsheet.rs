//! An Excel or OpenDocument spreadsheet, which becomes one table for each sheet. Our own reader writes them, and
//! neither GDAL nor tippecanoe runs.

use std::io;
use std::time::Duration;

use serde_json::{Value, json};

use crate::formats::Format;
use crate::job::{Failure, Tools};
use crate::reader::{self, spreadsheet::Sheet, spreadsheet::Size};
use crate::table;

/// A million rows take seconds. Longer than this is a file that was made to be slow, such as many sheets over one
/// part of empty rows, which our reader never sees. It would keep other jobs waiting until the job's own limit.
const READING: Duration = Duration::from_mins(20);

/// Reads the sheets through once, and says how much room their tables may take.
pub fn plan(tools: &Tools, format: Format) -> Result<u64, Failure> {
    let source = format!("/source/{}", format.source());
    let size: Size = tools.within(READING, || tools.read(format, &[reader::SHEETS_SIZE, &source]))?;
    // Each column takes a little of its own, however few its rows.
    Ok(table::room(size.bytes, size.cells).saturating_add(size.columns.saturating_mul(1024)))
}

pub fn convert(tools: &Tools, format: Format) -> Result<Value, Failure> {
    let source = format!("/source/{}", format.source());
    let sheets: Vec<Sheet> = tools.within(READING, || tools.read(format, &[reader::SHEETS, &source]))?;
    let mut layers = Vec::new();
    for (number, sheet) in sheets.iter().enumerate() {
        // Last, after every program that can write to the folder.
        if !tools.has_output(&table::name(number))? {
            return Err(io::Error::other("the output is not a plain file").into());
        }
        let columns: Vec<Value> = sheet
            .columns
            .iter()
            .map(|(name, kind)| json!({ "name": name, "type": kind }))
            .collect();
        layers.push(json!({ "name": sheet.name, "source": { "rows": sheet.rows, "columns": columns } }));
    }

    Ok(json!({ "kind": "table", "layers": layers }))
}
