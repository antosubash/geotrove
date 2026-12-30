//! The table of a layer that GDAL reads. `ogr2ogr` copies the layer to a GeoPackage first, which
//! keeps every value and shape as it is, and this reads that copy.

use std::fs;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode, OpenFlags};

use super::geoparquet::{self, Datum, Kind, Rows};
use super::{FEATURES_LAYER, Refusal, refuse};
use crate::table::Spec;
use crate::vector::quoted;

const DAMAGED: &str = "This file has values that cannot be read";
const NOT_UTF8: &str = "This file has text that is not valid (UTF-8)";

fn damaged<E>(_: E) -> Refusal {
    refuse(DAMAGED)
}

pub fn read(copy: &str, spec: &str, table: &str) -> Result<(), Refusal> {
    let spec: Spec = serde_json::from_slice(&fs::read(spec)?).map_err(std::io::Error::from)?;
    let database = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(damaged)?;

    // Every column of the copy, apart from the number of the row and the shape.
    let mut described = database
        .prepare("SELECT name FROM pragma_table_info('t')")
        .map_err(damaged)?;
    let names: Vec<String> = described
        .query_map([], |row| row.get(0))
        .and_then(Iterator::collect)
        .map_err(damaged)?;
    let names: Vec<&String> = names
        .iter()
        .filter(|name| **name != spec.row_column && **name != spec.shape_column)
        .collect();
    if names.len() != spec.columns.len() {
        return Err(refuse(DAMAGED));
    }

    let mut columns = Vec::new();
    let mut kinds = Vec::new();
    for (name, (given, kind, sub_type)) in names.iter().zip(&spec.columns) {
        let mut kind = Kind::of(kind, sub_type.as_deref());
        match kind {
            Kind::Date | Kind::DateTime { .. } => kind = time_kind(&database, name, kind)?,
            Kind::Int16 | Kind::Int32 => kind = integer_kind(&database, name, kind)?,
            _ => {}
        }
        columns.push((given.as_str(), kind));
        kinds.push(kind);
    }
    let mut rows = Rows::create(table, &columns, Some(&spec.shape_name), spec.crs.as_ref())?;

    let selected = names.iter().map(|name| quoted(name)).collect::<Vec<_>>();
    let selected = [vec![quoted(&spec.shape_column)], selected].concat().join(", ");
    let sql = format!("SELECT {selected} FROM t ORDER BY {}", quoted(&spec.row_column));
    let mut statement = database.prepare(&sql).map_err(damaged)?;
    let mut found = statement.query([]).map_err(damaged)?;
    while let Some(row) = found.next().map_err(damaged)? {
        let shape = match row.get_ref(0).map_err(damaged)? {
            ValueRef::Null => None,
            ValueRef::Blob(blob) => Some(wkb(blob).ok_or_else(|| refuse(DAMAGED))?),
            _ => return Err(refuse(DAMAGED)),
        };
        let mut cells = Vec::with_capacity(columns.len());
        for number in 1..=columns.len() {
            cells.push(match row.get_ref(number).map_err(damaged)? {
                ValueRef::Null => Datum::Null,
                ValueRef::Integer(value) => Datum::Integer(value),
                ValueRef::Real(value) => Datum::Real(value),
                ValueRef::Text(text) => Datum::Text(std::str::from_utf8(text).map_err(|_| refuse(NOT_UTF8))?),
                ValueRef::Blob(_) => return Err(refuse(DAMAGED)),
            });
        }
        if !rows.add(cells, shape)? {
            return Err(refuse(DAMAGED));
        }
    }
    rows.finish()?;
    drop(found);
    drop(statement);
    prepare_features(&database, &spec, &names, &kinds).map_err(failed_write)
}

/// A disk without room is nobody's fault, and the worker tries again. It learns of it from the text of the error.
fn failed_write(error: rusqlite::Error) -> Refusal {
    match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull | ErrorCode::SystemIoFailure) => std::io::Error::other(error.to_string()).into(),
        _ => refuse(DAMAGED),
    }
}

/// Copies the rows to a layer whose columns are declared as the attribute table has them, so that GDAL cuts no number
/// short. The columns are named by their place, and the key is the number of the row: GDAL drops a column whose name
/// differs from another only in case, or means the key of the row to the database.
fn prepare_features(database: &Connection, spec: &Spec, names: &[&String], kinds: &[Kind]) -> rusqlite::Result<()> {
    let shape = quoted(&spec.shape_column);
    let shape_type: String = database.query_row(
        "SELECT type FROM pragma_table_info('t') WHERE name = ?1",
        [&spec.shape_column],
        |row| row.get(0),
    )?;
    let declared = |kind: &Kind| match kind {
        Kind::Boolean => "BOOLEAN",
        Kind::Int16 => "SMALLINT",
        Kind::Int32 => "MEDIUMINT",
        Kind::Int64 => "INTEGER",
        Kind::Float64 => "REAL",
        Kind::Date => "DATE",
        Kind::DateTime { .. } => "DATETIME",
        Kind::Text => "TEXT",
    };
    let columns: String = (1..)
        .zip(kinds)
        .map(|(number, kind)| format!(", c{number} {}", declared(kind)))
        .collect();
    let values: String = names.iter().map(|name| format!(", {}", quoted(name))).collect();
    let row = quoted(&spec.row_column);
    let layer = FEATURES_LAYER;
    database.execute_batch(&format!(
        "BEGIN;
         CREATE TABLE {layer} (fid INTEGER PRIMARY KEY, {shape} {shape_type}{columns});
         INSERT INTO {layer} SELECT {row}, {shape}{values} FROM t;
         INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id)
             SELECT '{layer}', data_type, '{layer}', srs_id FROM gpkg_contents WHERE table_name = 't';
         INSERT INTO gpkg_geometry_columns (table_name, column_name, geometry_type_name, srs_id, z, m)
             SELECT '{layer}', column_name, geometry_type_name, srs_id, z, m
             FROM gpkg_geometry_columns WHERE table_name = 't';
         COMMIT;"
    ))
}

/// A GeoPackage may hold a number that is too large for a small type, such as `Int16`.
fn integer_kind(database: &Connection, name: &str, kind: Kind) -> Result<Kind, Refusal> {
    let sql = format!("SELECT min({0}), max({0}) FROM t", quoted(name));
    let (least, most): (Option<i64>, Option<i64>) = database
        .query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(damaged)?;
    let (least, most) = (least.unwrap_or(0), most.unwrap_or(0));
    let fits = |low: i64, high: i64| low <= least && most <= high;
    Ok(match kind {
        Kind::Int16 if fits(i16::MIN.into(), i16::MAX.into()) => Kind::Int16,
        _ if fits(i32::MIN.into(), i32::MAX.into()) => Kind::Int32,
        _ => Kind::Int64,
    })
}

/// A column of dates or times stays text if any value is not one, or if only some name a zone.
fn time_kind(database: &Connection, name: &str, kind: Kind) -> Result<Kind, Refusal> {
    let sql = format!("SELECT {0} FROM t WHERE {0} IS NOT NULL", quoted(name));
    let mut statement = database.prepare(&sql).map_err(damaged)?;
    let mut found = statement.query([]).map_err(damaged)?;
    let (mut zoned, mut unzoned) = (false, false);
    while let Some(row) = found.next().map_err(damaged)? {
        let Ok(text) = row.get_ref(0).map_err(damaged)?.as_str() else {
            return Ok(Kind::Text);
        };
        let is_one = match kind {
            Kind::Date => geoparquet::date(text).is_some(),
            _ => geoparquet::date_time(text).is_some(),
        };
        if !is_one {
            return Ok(Kind::Text);
        }
        if let Some((_, time)) = text.split_once(['T', ' ']) {
            let is_zoned = time.contains(['Z', '+', '-']);
            zoned |= is_zoned;
            unzoned |= !is_zoned;
        }
    }
    Ok(match kind {
        Kind::Date => Kind::Date,
        _ if zoned && unzoned => Kind::Text,
        _ => Kind::DateTime { zoned: !unzoned },
    })
}

/// The shape in a GeoPackage blob, which has a header and perhaps a box before the WKB.
fn wkb(blob: &[u8]) -> Option<&[u8]> {
    let [b'G', b'P', _, flags, ..] = blob else {
        return None;
    };
    let envelope = match (flags >> 1) & 0b111 {
        0 => 0,
        1 => 32,
        2 | 3 => 48,
        4 => 64,
        _ => return None,
    };
    blob.get(8 + envelope..)
}
