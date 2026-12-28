//! One feature: its row, its shape and its values.

use flatgeobuf::{ColumnType, GeometryType, read_geometry, size_prefixed_root_as_feature};
use geo::{Intersects, Rect, coord};
use geozero::geo_types::GeoWriter;
use geozero::geojson::GeoJsonWriter;
use serde_json::{Map, Value};

use crate::{Column, Damaged, FeatureError};

#[derive(Debug)]
pub struct Feature {
    /// The number of the row in the layer, from 1, as the attribute table orders them.
    pub row: u64,
    /// A GeoJSON geometry.
    pub geometry: Value,
    /// Every column of the layer, `null` where the row has no value.
    pub properties: Map<String, Value>,
}

/// Gives nothing for a shape that meets none of the areas.
pub(crate) fn read(
    bytes: &[u8],
    columns: &[Column],
    kind: GeometryType,
    areas: Option<&[[f64; 4]]>,
) -> Result<Option<Feature>, FeatureError> {
    let feature = size_prefixed_root_as_feature(bytes).map_err(|_| Damaged("a feature cannot be read"))?;
    let shape = feature.geometry().ok_or(Damaged("a feature has no shape"))?;
    let unreadable = |_| Damaged("a shape cannot be read");
    if let Some(areas) = areas {
        let mut writer = GeoWriter::new();
        read_geometry(&mut writer, &shape, kind).map_err(unreadable)?;
        let found = writer.take_geometry().ok_or(Damaged("a shape cannot be read"))?;
        let meets = |&[west, south, east, north]: &[f64; 4]| {
            found.intersects(&Rect::new(coord! { x: west, y: south }, coord! { x: east, y: north }))
        };
        if !areas.iter().any(meets) {
            return Ok(None);
        }
    }
    let mut written = Vec::new();
    read_geometry(&mut GeoJsonWriter::new(&mut written), &shape, kind).map_err(unreadable)?;
    // Fails for a coordinate that is not a number.
    let geometry = serde_json::from_slice(&written).map_err(|_| Damaged("a shape cannot be read"))?;

    let mut properties = values(feature.properties().map_or(&[][..], |values| values.bytes()), columns)?;
    let row = number_of(&mut properties, columns)?;
    Ok(Some(Feature {
        row,
        geometry,
        properties,
    }))
}

/// The number of the row of a feature, from 1.
pub(crate) fn row(bytes: &[u8], columns: &[Column]) -> Result<u64, FeatureError> {
    let feature = size_prefixed_root_as_feature(bytes).map_err(|_| Damaged("a feature cannot be read"))?;
    let properties = feature.properties().map_or(&[][..], |values| values.bytes());
    number_of(&mut values(properties, columns)?, columns)
}

/// Takes the number of the row, which is the first column.
fn number_of(properties: &mut Map<String, Value>, columns: &[Column]) -> Result<u64, FeatureError> {
    let row = columns.first().and_then(|column| properties.remove(&column.name));
    let row = row.and_then(|row| row.as_u64()).filter(|row| *row > 0);
    row.ok_or(Damaged("a feature has no row number"))
}

/// The values of a feature: the number of a column, then its value, for each column that has one.
fn values(mut bytes: &[u8], columns: &[Column]) -> Result<Map<String, Value>, FeatureError> {
    let mut values: Map<String, Value> = columns
        .iter()
        .map(|column| (column.name.clone(), Value::Null))
        .collect();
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
        values.insert(column.name.clone(), value);
    }
    Ok(values)
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], FeatureError> {
    let (start, rest) = bytes.split_first_chunk().ok_or(Damaged("a value is cut off"))?;
    *bytes = rest;
    Ok(*start)
}
