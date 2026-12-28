//! Writes a whole table as CSV or GeoJSON, a piece at a time.

use std::borrow::Cow;

use arrow_array::cast::AsArray;
use arrow_array::{Array, ArrayRef};
use arrow_cast::cast;
use arrow_cast::display::{ArrayFormatter, FormatOptions};
use arrow_schema::DataType;
use geozero::geojson::GeoJsonWriter;
use geozero::wkb::Wkb;
use geozero::wkt::WktWriter;
use geozero::{CoordDimensions, GeozeroGeometry};
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cell::{Cell, Kind, Values};
use crate::{Source, Table, TableError};

/// About as much text as is handed over at once.
const PIECE: usize = 64 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Csv,
    /// Only for shapes in longitude and latitude on WGS 84, which the caller has to know.
    Geojson,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportAsked {
    /// Counted from 1.
    pub layer: Option<usize>,
    pub format: Format,
    /// The coordinate system of the shapes, as people call it. CSV has nowhere else to say it.
    pub system: String,
}

/// A column of the file that is not the one with the shapes.
struct Property {
    name: String,
    /// Nothing for a list and the like, which are written as text.
    kind: Option<Kind>,
}

enum Column {
    Values(Values, Kind),
    /// Also the types that are no single value, turned into text.
    Other(ArrayRef),
}

impl<S: Source> Table<S> {
    /// Hands the file to `write`, piece by piece. The pieces together are the whole file only if this succeeds.
    pub fn export(
        &self,
        asked: &ExportAsked,
        write: &mut impl FnMut(&str) -> std::io::Result<()>,
    ) -> Result<(), TableError> {
        let fields = self.schema().fields();
        let shape = self
            .shape_column()
            .and_then(|name| fields.iter().position(|field| *field.name() == name));
        let properties: Vec<(usize, Property)> = fields
            .iter()
            .enumerate()
            .filter(|(at, _)| Some(*at) != shape)
            .map(|(at, field)| {
                let property = Property {
                    name: field.name().clone(),
                    kind: Kind::of(field.data_type()),
                };
                (at, property)
            })
            .collect();

        let mut out = Out {
            text: String::new(),
            write,
        };
        match asked.format {
            Format::Csv => {
                let mut names: Vec<Cow<str>> = properties.iter().map(|(_, column)| safe(&column.name)).collect();
                if let Some(at) = shape {
                    names.push(format!("{} (WKT, {})", fields[at].name(), asked.system).into());
                }
                out.line(&names)?;
            }
            Format::Geojson => out.add(r#"{"type":"FeatureCollection","features":["#)?,
        }

        let mut first = true;
        for group in 0..self.group_rows().count() {
            for batch in self.whole_group(group)? {
                let batch = batch?;
                let columns = properties
                    .iter()
                    .map(|(at, column)| {
                        Ok(match column.kind {
                            Some(kind) => Column::Values(Values::new(batch.column(*at))?, kind),
                            None => Column::Other(batch.column(*at).clone()),
                        })
                    })
                    .collect::<Result<Vec<_>, TableError>>()?;
                let shapes = shape
                    .map(|at| cast(batch.column(at), &DataType::LargeBinary))
                    .transpose()?;
                let shapes = shapes.as_ref().map(|array| array.as_binary::<i64>());
                for row in 0..batch.num_rows() {
                    let bytes = shapes.and_then(|shapes| shapes.is_valid(row).then(|| shapes.value(row)));
                    match asked.format {
                        Format::Csv => {
                            let mut cells = Vec::with_capacity(columns.len() + 1);
                            for column in &columns {
                                cells.push(csv_cell(column, row)?);
                            }
                            if shape.is_some() {
                                cells.push(bytes.and_then(wkt).unwrap_or_default().into());
                            }
                            out.line(&cells)?;
                        }
                        Format::Geojson => {
                            if !std::mem::take(&mut first) {
                                out.add(",")?;
                            }
                            out.add(r#"{"type":"Feature","properties":{"#)?;
                            for (index, ((_, property), column)) in properties.iter().zip(&columns).enumerate() {
                                let comma = if index > 0 { "," } else { "" };
                                let name = Value::from(property.name.as_str());
                                out.add(&format!("{comma}{name}:{}", json_value(column, row)?))?;
                            }
                            out.add(r#"},"geometry":"#)?;
                            out.add(bytes.and_then(geojson).as_deref().unwrap_or("null"))?;
                            out.add("}")?;
                        }
                    }
                }
            }
        }
        if asked.format == Format::Geojson {
            out.add("]}\n")?;
        }
        out.flush()?;
        Ok(())
    }
}

struct Out<'a, W> {
    text: String,
    write: &'a mut W,
}

impl<W: FnMut(&str) -> std::io::Result<()>> Out<'_, W> {
    fn add(&mut self, text: &str) -> std::io::Result<()> {
        self.text.push_str(text);
        if self.text.len() >= PIECE {
            self.flush()?;
        }
        Ok(())
    }

    fn line(&mut self, cells: &[Cow<str>]) -> std::io::Result<()> {
        for (index, cell) in cells.iter().enumerate() {
            if index > 0 {
                self.add(",")?;
            }
            // Also quoted when empty and alone, or the line would be read as no row at all.
            if cell.contains([',', '"', '\n', '\r']) || (cell.is_empty() && cells.len() == 1) {
                self.add("\"")?;
                self.add(&cell.replace('"', "\"\""))?;
                self.add("\"")?;
            } else {
                self.add(cell)?;
            }
        }
        self.add("\r\n")
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let mut rest = self.text.as_str();
        while !rest.is_empty() {
            // A long value is split, so that no piece is much longer than the others.
            let mut end = rest.len().min(PIECE);
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            (self.write)(&rest[..end])?;
            rest = &rest[end..];
        }
        self.text.clear();
        Ok(())
    }
}

/// Keeps a spreadsheet from running a text as a formula. Only for texts: a negative number stays a number.
fn safe(text: &str) -> Cow<'_, str> {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠']) {
        format!("'{text}").into()
    } else {
        text.into()
    }
}

fn csv_cell(column: &Column, row: usize) -> Result<Cow<'_, str>, TableError> {
    Ok(match column {
        Column::Values(values, kind) => match values.cell(row) {
            Cell::Empty => "".into(),
            Cell::Text(text) => match text {
                Cow::Borrowed(text) => safe(text),
                Cow::Owned(text) => safe(&text).into_owned().into(),
            },
            Cell::Real(value) if !value.is_finite() => value.to_string().into(),
            cell => match cell.shown(*kind) {
                Value::String(text) => text.into(),
                value => value.to_string().into(),
            },
        },
        Column::Other(array) => match other(array, row)? {
            Some(text) => safe(&text).into_owned().into(),
            None => "".into(),
        },
    })
}

fn json_value(column: &Column, row: usize) -> Result<Value, TableError> {
    Ok(match column {
        Column::Values(values, kind) => match values.cell(row) {
            // Unlike `shown`, without cutting it off.
            Cell::Text(text) => text.as_ref().into(),
            cell => cell.shown(*kind),
        },
        Column::Other(array) => other(array, row)?.map_or(Value::Null, Value::from),
    })
}

fn other(array: &ArrayRef, row: usize) -> Result<Option<String>, TableError> {
    if array.is_null(row) {
        return Ok(None);
    }
    let format = FormatOptions::default();
    let text = ArrayFormatter::try_new(array, &format)?.value(row).try_to_string()?;
    Ok(Some(text))
}

/// Whether the WKB of a shape has heights.
fn dimensions(wkb: &[u8]) -> CoordDimensions {
    let mut dimensions = CoordDimensions::default();
    if let Some(&[order, a, b, c, d]) = wkb.first_chunk::<5>() {
        let kind = if order == 0 {
            u32::from_be_bytes([a, b, c, d])
        } else {
            u32::from_le_bytes([a, b, c, d])
        };
        dimensions.z = kind & 0x8000_0000 != 0 || matches!((kind & 0xffff) / 1000, 1 | 3);
    }
    dimensions
}

/// Nothing for bytes that are no shape.
fn wkt(wkb: &[u8]) -> Option<String> {
    let mut text = Vec::new();
    Wkb(wkb)
        .process_geom(&mut WktWriter::with_dims(&mut text, dimensions(wkb)))
        .ok()?;
    String::from_utf8(text).ok()
}

/// Nothing also for a shape that GeoJSON cannot hold, such as an empty point.
fn geojson(wkb: &[u8]) -> Option<String> {
    let mut text = Vec::new();
    Wkb(wkb)
        .process_geom(&mut GeoJsonWriter::with_dims(&mut text, dimensions(wkb)))
        .ok()?;
    let text = String::from_utf8(text).ok()?;
    serde_json::from_str::<IgnoredAny>(&text).is_ok().then_some(text)
}
