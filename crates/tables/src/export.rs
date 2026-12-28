//! Writes a whole table as CSV or GeoJSON, a piece at a time.

use std::borrow::Cow;
use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::{Array, ArrayRef};
use arrow_cast::cast;
use arrow_cast::display::{ArrayFormatter, FormatOptions};
use arrow_schema::{DataType, FieldRef, TimeUnit};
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

enum Column {
    Values(Values, Kind),
    /// Numbers with more digits than a floating point number holds, which are written as they are stored.
    Decimal(ArrayRef),
    /// Lists and the like, and times with finer parts than microseconds, turned into text with what follows it.
    Other(ArrayRef, &'static str),
}

impl Column {
    fn new(array: &ArrayRef) -> Result<Self, TableError> {
        // A value that is stored once and pointed to is what it points to.
        let array = match array.data_type() {
            DataType::Dictionary(_, value) => cast(array, value)?,
            _ => array.clone(),
        };
        Ok(match array.data_type() {
            DataType::Decimal32(_, scale) | DataType::Decimal64(_, scale) | DataType::Decimal128(_, scale)
                if *scale != 0 =>
            {
                Self::Decimal(array)
            }
            DataType::Decimal256(..) => Self::Decimal(array),
            DataType::Timestamp(TimeUnit::Nanosecond, zone) => {
                let utc = if zone.is_some() { "Z" } else { "" };
                Self::Other(cast(&array, &without_zones(array.data_type()))?, utc)
            }
            kind => match Kind::of(kind) {
                Some(kind) => Self::Values(Values::new(&array)?, kind),
                None => Self::Other(cast(&array, &without_zones(kind))?, ""),
            },
        })
    }
}

/// The same type with every time in UTC and no zone named, because only offsets can be written, and not names such as
/// `UTC` or `Europe/Vienna`.
fn without_zones(kind: &DataType) -> DataType {
    let field = |field: &FieldRef| Arc::new(field.as_ref().clone().with_data_type(without_zones(field.data_type())));
    match kind {
        DataType::Timestamp(unit, _) => DataType::Timestamp(*unit, None),
        DataType::List(item) => DataType::List(field(item)),
        DataType::LargeList(item) => DataType::LargeList(field(item)),
        DataType::FixedSizeList(item, length) => DataType::FixedSizeList(field(item), *length),
        DataType::Struct(fields) => DataType::Struct(fields.iter().map(field).collect()),
        DataType::Map(entries, sorted) => DataType::Map(field(entries), *sorted),
        kind => kind.clone(),
    }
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
        let properties: Vec<(usize, &str)> = fields
            .iter()
            .enumerate()
            .filter(|(at, _)| Some(*at) != shape)
            .map(|(at, field)| (at, field.name().as_str()))
            .collect();

        let mut out = Out {
            text: String::new(),
            write,
        };
        match asked.format {
            Format::Csv => {
                let mut names: Vec<Cow<str>> = properties.iter().map(|(_, name)| safe(name)).collect();
                if let Some(at) = shape {
                    // Both parts of this name come from the file as well.
                    let name = format!("{} (WKT, {})", fields[at].name(), asked.system);
                    names.push(safe(&name).into_owned().into());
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
                    .map(|(at, _)| Column::new(batch.column(*at)))
                    .collect::<Result<Vec<_>, _>>()?;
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
                            for (index, ((_, name), column)) in properties.iter().zip(&columns).enumerate() {
                                if index > 0 {
                                    out.add(",")?;
                                }
                                out.add(&Value::from(*name).to_string())?;
                                out.add(":")?;
                                out.add(&json_value(column, row)?)?;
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
        // A long text is handed on as it is, so that it is not held twice.
        if self.text.len() + text.len() >= PIECE {
            self.flush()?;
            return split(text, self.write);
        }
        self.text.push_str(text);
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
        split(&self.text, self.write)?;
        self.text.clear();
        Ok(())
    }
}

/// Splits a long text, so that no piece is much longer than the others.
fn split(mut rest: &str, write: &mut impl FnMut(&str) -> std::io::Result<()>) -> std::io::Result<()> {
    while !rest.is_empty() {
        let mut end = rest.len().min(PIECE);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        write(&rest[..end])?;
        rest = &rest[end..];
    }
    Ok(())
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
        // A number, so a minus in front of it stays.
        Column::Decimal(array) => other(array, row)?.unwrap_or_default().into(),
        Column::Other(array, after) => match other(array, row)? {
            Some(text) => safe(&format!("{text}{after}")).into_owned().into(),
            None => "".into(),
        },
    })
}

/// The value as it stands in the JSON text.
fn json_value(column: &Column, row: usize) -> Result<String, TableError> {
    Ok(match column {
        Column::Values(values, kind) => match values.cell(row) {
            // Unlike `shown`, without cutting it off.
            Cell::Text(text) => Value::from(text.as_ref()).to_string(),
            Cell::Empty if *kind == Kind::Text && !values.is_missing(row) => r#""""#.to_owned(),
            cell => cell.shown(*kind).to_string(),
        },
        // A decimal is written as a JSON number is, with all its digits.
        Column::Decimal(array) => other(array, row)?.unwrap_or_else(|| "null".to_owned()),
        Column::Other(array, after) => other(array, row)?
            .map_or(Value::Null, |text| format!("{text}{after}").into())
            .to_string(),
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

/// How deep shapes may be nested in one another.
const DEPTH: usize = 32;

/// Heights and measures, which the type of a shape tells.
fn dimensions(kind: u32) -> CoordDimensions {
    CoordDimensions {
        z: matches!(kind / 1000, 1 | 3),
        m: matches!(kind / 1000, 2 | 3),
        ..CoordDimensions::default()
    }
}

/// Turns surfaces of triangles and polygons, which neither writer knows, into multipolygons, by changing the types in
/// the WKB. Their layout is the same. Gives the type of the shape, or nothing if these are no bytes of a shape.
fn plain_surfaces(wkb: &mut [u8], at: &mut usize, depth: usize) -> Option<u32> {
    let little = *wkb.get(*at)? == 1;
    let next = |wkb: &[u8], at: &mut usize| {
        let bytes = *wkb.get(*at..)?.first_chunk::<4>()?;
        *at += 4;
        Some(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };
    *at += 1;
    let start = *at;
    let kind = next(wkb, at)?;
    let point = 8 * (2 + usize::from(dimensions(kind).z) + usize::from(dimensions(kind).m));
    let plain = match kind % 1000 {
        15 | 16 => kind - kind % 1000 + 6,
        17 => kind - 14,
        _ => kind,
    };
    let bytes = if little {
        plain.to_le_bytes()
    } else {
        plain.to_be_bytes()
    };
    wkb.get_mut(start..start + 4)?.copy_from_slice(&bytes);
    let skip = |at: &mut usize, points: u32| {
        *at = at.checked_add(usize::try_from(points).ok()?.checked_mul(point)?)?;
        Some(())
    };
    match plain % 1000 {
        1 => skip(at, 1)?,
        2 => {
            let points = next(wkb, at)?;
            skip(at, points)?;
        }
        3 => {
            for _ in 0..next(wkb, at)? {
                let points = next(wkb, at)?;
                skip(at, points)?;
            }
        }
        4..=7 if depth < DEPTH => {
            for _ in 0..next(wkb, at)? {
                plain_surfaces(wkb, at, depth + 1)?;
            }
        }
        _ => return None,
    }
    Some(plain)
}

/// The shape in a form that both writers know, with its dimensions.
fn readable(wkb: &[u8]) -> Option<(Vec<u8>, CoordDimensions)> {
    let mut wkb = wkb.to_vec();
    let kind = plain_surfaces(&mut wkb, &mut 0, 0)?;
    Some((wkb, dimensions(kind)))
}

/// Nothing for bytes that are no shape.
fn wkt(wkb: &[u8]) -> Option<String> {
    let (wkb, dimensions) = readable(wkb)?;
    let mut text = Vec::new();
    Wkb(wkb)
        .process_geom(&mut WktWriter::with_dims(&mut text, dimensions))
        .ok()?;
    let text = String::from_utf8(text).ok()?;
    // The writer does not say what a third and fourth number are, so a measure would read as a height.
    Some(match (dimensions.z, dimensions.m) {
        (false, false) => text,
        (true, false) => tagged(&text, "Z"),
        (false, true) => tagged(&text, "M"),
        (true, true) => tagged(&text, "ZM"),
    })
}

/// Puts the tag behind the name of every shape.
fn tagged(mut rest: &str, tag: &str) -> String {
    let mut tagged = String::with_capacity(rest.len() + 16);
    while let Some(start) = rest.find(|c: char| c.is_ascii_uppercase()) {
        let word = &rest[start..];
        let end = start + word.find(|c: char| !c.is_ascii_uppercase()).unwrap_or(word.len());
        tagged.push_str(&rest[..end]);
        // Only the name of a shape is followed by these. A missing number is written as `NaN`.
        if rest[end..].starts_with('(') || rest[end..].starts_with(" EMPTY") {
            tagged.push(' ');
            tagged.push_str(tag);
            tagged.push(' ');
            rest = rest[end..].trim_start();
        } else {
            rest = &rest[end..];
        }
    }
    tagged.push_str(rest);
    tagged
}

/// Nothing also for a shape that GeoJSON cannot hold, such as an empty point.
fn geojson(wkb: &[u8]) -> Option<String> {
    let (wkb, mut dimensions) = readable(wkb)?;
    // GeoJSON holds heights, and no measures.
    dimensions.m = false;
    geojson_with(&wkb, dimensions).or_else(|| {
        // A height that is missing cannot stand in JSON, so this shape goes without heights.
        dimensions.z = false;
        geojson_with(&wkb, dimensions)
    })
}

fn geojson_with(wkb: &[u8], dimensions: CoordDimensions) -> Option<String> {
    let mut text = Vec::new();
    Wkb(wkb)
        .process_geom(&mut GeoJsonWriter::with_dims(&mut text, dimensions))
        .ok()?;
    let text = String::from_utf8(text).ok()?;
    serde_json::from_str::<IgnoredAny>(&text).is_ok().then_some(text)
}
