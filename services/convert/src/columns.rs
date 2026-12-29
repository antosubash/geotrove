//! GDAL leaves out a column of a GeoPackage whose type the format does not name, such as `BIGINT`
//! or `VARCHAR(8)`, and only warns. Programs other than GDAL write such columns, so they are read
//! through SQL, with the type that SQLite would take them for.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::formats::Format;
use crate::job::{Failure, Tools};
use crate::vector::quoted;

/// The name under which a query must read the layer, for [`Cast::select`].
pub const SOURCE: &str = "source";

/// The type as which a column that GDAL leaves out is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cast {
    Integer,
    Real,
    Text,
    /// A type that says nothing about the values, such as `JSON`, `UUID` or none. It is read as
    /// text, unless the column holds binary data.
    Other,
}

impl Cast {
    /// Nothing for a type that GDAL reads itself, and for binary ones, which the map leaves out.
    fn of(declared: &str) -> Option<Self> {
        let declared = declared.to_ascii_uppercase();
        let base = declared.split('(').next().unwrap_or_default().trim();
        match base {
            "BOOLEAN" | "TINYINT" | "SMALLINT" | "MEDIUMINT" | "INT" | "INTEGER" | "FLOAT" | "DOUBLE" | "REAL"
            | "NUMERIC" | "TEXT" | "DATE" | "DATETIME" => {
                // GDAL takes a size only after TEXT and BLOB.
                if base == declared || base == "TEXT" {
                    return None;
                }
            }
            "GEOMETRY" | "POINT" | "LINESTRING" | "POLYGON" | "MULTIPOINT" | "MULTILINESTRING" | "MULTIPOLYGON"
            | "GEOMETRYCOLLECTION" | "CIRCULARSTRING" | "COMPOUNDCURVE" | "CURVEPOLYGON" | "MULTICURVE"
            | "MULTISURFACE" | "CURVE" | "SURFACE" => return None,
            "IMAGE" => return None,
            _ if base.contains("BLOB") => return None,
            // `CHAR BINARY` is text that is compared by its bytes.
            _ if base.contains("BINARY") && !is_text(base) => return None,
            _ => {}
        }
        let integer = base.split([' ', '_']).any(|word| {
            matches!(
                word,
                "INTEGER" | "BIGINT" | "TINYINT" | "SMALLINT" | "MEDIUMINT" | "LONGINT"
            ) || matches!(word, "BOOL" | "BOOLEAN")
                || ["INT", "UINT"].iter().any(|start| {
                    let rest = word.strip_prefix(start);
                    rest.is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_digit()))
                })
        });
        let real = ["REAL", "FLOA", "DOUB", "DECIMAL", "NUMERIC", "NUMBER"];
        Some(match base {
            _ if is_text(base) => Self::Text,
            _ if real.iter().any(|word| base.contains(word)) => Self::Real,
            _ if integer => Self::Integer,
            _ => Self::Other,
        })
    }

    /// The name that GDAL gives the type of the column.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Integer => "Integer64",
            Self::Real => "Real",
            Self::Text | Self::Other => "String",
        }
    }

    /// The column in the result of a query. GDAL takes the type of a result from the last part of a
    /// `UNION`, which is a column with that type and no rows. A plain `CAST` has no type, and GDAL
    /// would take text for it if the first row were empty.
    pub fn select(self, name: &str) -> String {
        let name = quoted(name);
        let (cast, typed) = match self {
            Self::Integer => ("INTEGER", "srs_id"),
            Self::Real => ("REAL", "min_x"),
            Self::Text | Self::Other => ("TEXT", "table_name"),
        };
        format!(
            "(SELECT CAST({SOURCE}.{name} AS {cast}) \
             UNION ALL SELECT {typed} FROM gpkg_contents WHERE 0) AS {name}"
        )
    }
}

fn is_text(declared: &str) -> bool {
    ["CHAR", "CLOB", "TEXT"].iter().any(|word| declared.contains(word))
}

/// A column as the database declares it.
#[derive(Deserialize)]
pub struct Declared {
    pub name: String,
    #[serde(rename = "type")]
    declared: String,
}

impl Declared {
    /// Nothing if GDAL reads the column itself.
    pub fn cast(&self) -> Option<Cast> {
        Cast::of(&self.declared)
    }
}

#[derive(Deserialize)]
struct Answer<T> {
    layers: Vec<Rows<T>>,
}

#[derive(Deserialize)]
struct Rows<T> {
    features: Vec<Row<T>>,
}

#[derive(Deserialize)]
struct Row<T> {
    properties: T,
}

/// The columns of a layer as the database has them, in their order.
pub fn declared(
    tools: &Tools,
    format: Format,
    path: &str,
    config: &[&str],
    layer: &str,
) -> Result<Vec<Declared>, Failure> {
    let sql = format!(
        "SELECT name, type FROM pragma_table_xinfo('{}') WHERE hidden <> 1",
        layer.replace('\'', "''")
    );
    let rows: Vec<Row<Declared>> = query(tools, format, path, config, &sql)?;
    Ok(rows.into_iter().map(|row| row.properties).collect())
}

/// Those of these columns that hold binary data in some row. The query is shorter than the one
/// that copies them, so it fits into a command wherever that one does.
pub fn binary<'a>(
    tools: &Tools,
    format: Format,
    path: &str,
    config: &[&str],
    layer: &str,
    names: &[&'a str],
) -> Result<Vec<&'a str>, Failure> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let tests: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(number, name)| format!("max(typeof({}) = 'blob') AS c{number}", quoted(name)))
        .collect();
    let sql = format!("SELECT {} FROM {}", tests.join(", "), quoted(layer));
    let mut rows: Vec<Row<Value>> = query(tools, format, path, config, &sql)?;
    let answers = rows.pop().ok_or_else(|| format.damaged())?.properties;
    let held = |number: &usize| answers[format!("c{number}")] == 1;
    Ok((0..names.len()).filter(held).map(|number| names[number]).collect())
}

fn query<T: DeserializeOwned>(
    tools: &Tools,
    format: Format,
    path: &str,
    config: &[&str],
    sql: &str,
) -> Result<Vec<Row<T>>, Failure> {
    let query = ["-ro", "-json", "-features"];
    let args = [&query[..], config, format.open_options(), &["-sql", sql, path]].concat();
    let finished = tools.gdal(&[format.driver()], "ogrinfo", &args)?;
    let answer = finished.json::<Answer<T>>().filter(|_| finished.code == 0);
    let rows = answer.ok_or_else(|| format.damaged())?.layers.pop();
    Ok(rows.ok_or_else(|| format.damaged())?.features)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_that_gdal_leaves_out_are_read_as_sqlite_takes_them() {
        let casts = [
            (
                Cast::Integer,
                "BIGINT/int8/UNSIGNED BIG INT/BOOL/INT64/BIGINT UNSIGNED/LONG INTEGER/UNSIGNED_BIG_INT",
            ),
            (
                Cast::Real,
                "DECIMAL(10,2)/NUMERIC(8)/NUMBER/FLOAT8/DOUBLE PRECISION/FLOATING POINT",
            ),
            (Cast::Text, "VARCHAR(3)/CHAR(2)/CLOB/CHAR BINARY"),
            (Cast::Other, "/JSON/TIME/TIMESTAMP/INTERVAL/UUID/GEOPOINT"),
        ];
        for (cast, types) in casts {
            for declared in types.split('/') {
                assert_eq!(Cast::of(declared), Some(cast), "{declared}");
            }
        }
        let left = "integer/MEDIUMINT/TEXT/TEXT(3)/BLOB/BLOB(9)/VARBINARY(16)/IMAGE/DATETIME/POINT";
        for declared in left.split('/') {
            assert_eq!(Cast::of(declared), None, "{declared}");
        }
    }
}
