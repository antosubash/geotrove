//! GDAL leaves out a column of a GeoPackage whose type the format does not name, such as `BIGINT`
//! or `VARCHAR(8)`, and only warns. Programs other than GDAL write such columns, so they are read
//! through SQL, with the type that SQLite would take them for.

use serde::Deserialize;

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
            _ if base.contains("BLOB") => return None,
            _ => {}
        }
        let integer = base.ends_with("INT")
            || base.starts_with("BOOL")
            || base
                .strip_prefix("INT")
                .is_some_and(|rest| rest == "EGER" || rest.bytes().all(|byte| byte.is_ascii_digit()));
        let real = ["REAL", "FLOA", "DOUB", "DECIMAL", "NUMERIC", "NUMBER"];
        Some(match base {
            _ if base.contains("CHAR") => Self::Text,
            _ if integer => Self::Integer,
            _ if real.iter().any(|word| base.contains(word)) => Self::Real,
            _ => Self::Text,
        })
    }

    /// The name that GDAL gives the type of the column.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Integer => "Integer64",
            Self::Real => "Real",
            Self::Text => "String",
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
            Self::Text => ("TEXT", "table_name"),
        };
        format!(
            "(SELECT CAST({SOURCE}.{name} AS {cast}) \
             UNION ALL SELECT {typed} FROM gpkg_contents WHERE 0) AS {name}"
        )
    }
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
struct Answer {
    layers: Vec<Rows>,
}

#[derive(Deserialize)]
struct Rows {
    features: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    properties: Declared,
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
        "SELECT name, type FROM pragma_table_info('{}')",
        layer.replace('\'', "''")
    );
    let query = ["-ro", "-json", "-features"];
    let args = [&query[..], config, format.open_options(), &["-sql", &sql, path]].concat();
    let finished = tools.run("ogrinfo", &args)?;
    let answer = finished.json::<Answer>().filter(|_| finished.code == 0);
    let rows = answer.ok_or_else(|| format.damaged())?.layers.pop();
    let rows = rows.ok_or_else(|| format.damaged())?.features;
    Ok(rows.into_iter().map(|row| row.properties).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_that_gdal_leaves_out_are_read_as_sqlite_takes_them() {
        let casts = [
            (Cast::Integer, "BIGINT int8 UNSIGNED_BIG_INT BOOL INT64"),
            (Cast::Real, "DECIMAL(10,2) NUMERIC(8) NUMBER FLOAT8 REAL4"),
            (Cast::Text, "VARCHAR(3) CHAR(2) JSON TIME TIMESTAMP INTERVAL UUID"),
        ];
        for (cast, types) in casts {
            for declared in types.split(' ') {
                assert_eq!(Cast::of(declared), Some(cast), "{declared}");
            }
        }
        assert_eq!(Cast::of("DOUBLE PRECISION"), Some(Cast::Real));
        assert_eq!(Cast::of(""), Some(Cast::Text));
        for declared in "integer MEDIUMINT TEXT TEXT(3) BLOB BLOB(9) DATETIME POINT".split(' ') {
            assert_eq!(Cast::of(declared), None, "{declared}");
        }
    }
}
