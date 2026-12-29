//! One feature: its row, its shape and its values.

use flatbuffers::VerifierOptions;
use flatgeobuf::{ColumnType, Geometry, GeometryType, read_geometry, size_prefixed_root_as_feature_with_opts};
use geo::{Intersects, Rect, coord};
use geozero::geo_types::GeoWriter;
use geozero::geojson::GeoJsonWriter;
use serde::de::IgnoredAny;
use serde_json::Value;

use crate::{Column, Damaged, FeatureError};

#[derive(Debug)]
pub struct Feature {
    /// The number of the row in the layer, from 1, as the attribute table orders them.
    pub row: u64,
    /// A GeoJSON geometry, as text. As a tree of values, a large one would take many times its size.
    pub geometry: String,
    /// The value of each column of the attribute table, in its order, `null` where the row has none.
    pub values: Vec<Value>,
}

pub(crate) enum Read {
    Found(Feature),
    /// It meets none of the areas.
    Outside,
    /// It has a coordinate that is not a number, so it lies nowhere.
    Nowhere,
}

/// A shape of many parts has a table of FlatBuffers for each, far more than its verifier allows by default.
fn parse(bytes: &[u8]) -> Result<flatgeobuf::Feature<'_>, FeatureError> {
    let limits = VerifierOptions {
        // No table takes less than this, so more of them share their bytes.
        max_tables: bytes.len() / 8 + 16,
        ..VerifierOptions::default()
    };
    size_prefixed_root_as_feature_with_opts(&limits, bytes).map_err(|_| Damaged("a feature cannot be read"))
}

/// Reads a feature, if it meets one of the areas.
pub(crate) fn read(
    bytes: &[u8],
    columns: &[Column],
    kind: GeometryType,
    areas: Option<&[[f64; 4]]>,
) -> Result<Read, FeatureError> {
    let feature = parse(bytes)?;
    let shape = feature.geometry().ok_or(Damaged("a feature has no shape"))?;
    // Parts that share their coordinates would be read over and over, and a small file fill the memory.
    check_size(&shape, &mut (bytes.len() as u64), 0)?;
    if !is_finite(&shape) {
        return Ok(Read::Nowhere);
    }
    let unreadable = |_| Damaged("a shape cannot be read");
    if let Some(areas) = areas {
        let mut writer = GeoWriter::new();
        read_geometry(&mut writer, &shape, kind).map_err(unreadable)?;
        let found = writer.take_geometry().ok_or(Damaged("a shape cannot be read"))?;
        let meets = |&[west, south, east, north]: &[f64; 4]| {
            found.intersects(&Rect::new(coord! { x: west, y: south }, coord! { x: east, y: north }))
        };
        if !areas.iter().any(meets) {
            return Ok(Read::Outside);
        }
    }
    let mut written = Vec::new();
    read_geometry(&mut GeoJsonWriter::new(&mut written), &shape, kind).map_err(unreadable)?;
    // Some kinds of shape are written without their type, which is no JSON. This builds nothing to find out.
    serde_json::from_slice::<IgnoredAny>(&written).map_err(|_| Damaged("a shape cannot be read"))?;
    let geometry = String::from_utf8(written).map_err(|_| Damaged("a shape cannot be read"))?;

    let mut values = values(feature.properties().map_or(&[][..], |values| values.bytes()), columns)?;
    let row = number_of(&mut values)?;
    Ok(Read::Found(Feature { row, geometry, values }))
}

/// Takes from `left` what a shape would take if no part of it were used twice.
fn check_size(shape: &Geometry, left: &mut u64, depth: u8) -> Result<(), FeatureError> {
    let numbers = shape.xy().map_or(0, |xy| xy.len() as u64);
    let ends = shape.ends().map_or(0, |ends| ends.len() as u64);
    let takes = 8 * numbers + 4 * ends + 8;
    *left = left.checked_sub(takes).ok_or(Damaged("a shape repeats its parts"))?;
    if depth > 32 {
        return Err(Damaged("a shape has parts within parts without end"));
    }
    for part in shape.parts().into_iter().flatten() {
        check_size(&part, left, depth + 1)?;
    }
    Ok(())
}

fn is_finite(shape: &Geometry) -> bool {
    let here = shape.xy().is_none_or(|xy| xy.iter().all(f64::is_finite));
    here && shape.parts().into_iter().flatten().all(|part| is_finite(&part))
}

/// The number of the row of a feature, from 1.
pub(crate) fn row(bytes: &[u8], columns: &[Column]) -> Result<u64, FeatureError> {
    let feature = parse(bytes)?;
    let properties = feature.properties().map_or(&[][..], |values| values.bytes());
    number_of(&mut values(properties, columns)?)
}

/// Takes the number of the row, which is the first column.
fn number_of(values: &mut Vec<Value>) -> Result<u64, FeatureError> {
    let row = (!values.is_empty()).then(|| values.remove(0));
    let row = row.and_then(|row| row.as_u64()).filter(|row| *row > 0);
    row.ok_or(Damaged("a feature has no row number"))
}

/// The values of a feature: the number of a column, then its value, for each column that has one.
fn values(mut bytes: &[u8], columns: &[Column]) -> Result<Vec<Value>, FeatureError> {
    let mut values = vec![Value::Null; columns.len()];
    while !bytes.is_empty() {
        let number = u16::from_le_bytes(take(&mut bytes)?);
        let column = columns
            .get(usize::from(number))
            .ok_or(Damaged("there is no such column"))?;
        let value = match column.kind {
            ColumnType::Bool => Value::Bool(take::<1>(&mut bytes)? != [0]),
            ColumnType::Byte => i8::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::UByte => u8::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::Short => i16::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::UShort => u16::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::Int => i32::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::UInt => u32::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::Long => i64::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::ULong => u64::from_le_bytes(take(&mut bytes)?).into(),
            // JSON has no number for these.
            ColumnType::Float => f32::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::Double => f64::from_le_bytes(take(&mut bytes)?).into(),
            ColumnType::String | ColumnType::Json | ColumnType::DateTime | ColumnType::Binary => {
                let length = u32::from_le_bytes(take(&mut bytes)?) as usize;
                let (text, rest) = bytes.split_at_checked(length).ok_or(Damaged("a value is cut off"))?;
                bytes = rest;
                String::from_utf8_lossy(text).into_owned().into()
            }
            _ => return Err(Damaged("a column is of no known kind")),
        };
        values[usize::from(number)] = value;
    }
    Ok(values)
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], FeatureError> {
    let (start, rest) = bytes.split_first_chunk().ok_or(Damaged("a value is cut off"))?;
    *bytes = rest;
    Ok(*start)
}
