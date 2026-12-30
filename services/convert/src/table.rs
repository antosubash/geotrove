//! The attribute table of each layer of a map, as GeoParquet, and with it the shapes that can be searched by area.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::columns;
use crate::features;
use crate::formats::{self, Format};
use crate::job::{Failure, Tools};
use crate::reader::{self, geoparquet::free_name};
use crate::vector::quoted;

/// GDAL writes no more columns than this to a GeoPackage, with the two that it adds.
const MOST_COLUMNS: usize = 1998;

/// The copy of a layer that our reader turns into the table, and what it needs to know about it.
pub const COPY: &str = "table.gpkg";
const SPEC: &str = "table.json";

#[derive(Serialize, Deserialize)]
pub struct Spec {
    /// Name, type and subtype as GDAL names them.
    pub columns: Vec<(String, String, Option<String>)>,
    /// The column of the copy that numbers the rows, and the one with the shapes.
    pub row_column: String,
    pub shape_column: String,
    /// The name of the column with the shapes in the table.
    pub shape_name: String,
    /// The system of the source, as PROJJSON.
    pub crs: Option<Value>,
}

/// A layer that GDAL reads as it is.
pub struct Layer<'a> {
    /// The file, as the sandbox sees it.
    pub path: &'a str,
    pub config: &'a [&'a str],
    pub name: &'a str,
    /// The name of its column of shapes, which may be empty.
    pub shape: &'a str,
    /// Without binary ones: name, type and subtype.
    pub columns: Vec<(String, String, Option<String>)>,
    /// Each of them as a query of a GeoPackage reads it, under the name [`columns::SOURCE`].
    pub select: Vec<String>,
    pub crs: Option<Value>,
}

/// The room that a table without shapes may take, from the text of its values and names and the places it has for
/// values.
pub fn room(text: u64, cells: u64) -> u64 {
    text.saturating_mul(2).saturating_add(cells.saturating_mul(10))
}

/// The name of the table of layer `number` of the map, in `work/`.
pub fn name(number: usize) -> String {
    format!("table-{number}.parquet")
}

/// A CSV or GeoParquet file, which our own code reads.
pub fn from_upload(tools: &Tools, format: Format, number: usize) -> Result<(), Failure> {
    let source = format!("/source/{}", format.source());
    let command = match format {
        Format::Csv => reader::CSV_TABLE,
        _ => reader::PARQUET_TABLE,
    };
    tools.read::<()>(format, &[command, &source, &name(number)])?;
    features::from_upload(tools, format, number)
}

pub fn from_layer(tools: &Tools, format: Format, layer: Layer, number: usize) -> Result<(), Failure> {
    if layer.columns.len() > MOST_COLUMNS {
        return Err(Failure::refused("This file has too many columns"));
    }
    let taken = || layer.columns.iter().map(|(name, ..)| name.as_str());
    let (row_column, shape_column) = (free_name("row_number", taken()), free_name("shape", taken()));
    let fid = format!("FID={row_column}");
    let geometry = format!("GEOMETRY_NAME={shape_column}");

    let mut args = format.open_options().to_vec();
    args.extend(layer.config);
    args.extend(["-f", "GPKG", "-unsetFid", "-nln", "t", "-nlt", "CONVERT_TO_LINEAR"]);
    args.extend(["-lco", "SPATIAL_INDEX=NO", "-lco", &fid, "-lco", &geometry]);
    let sql;
    if format == Format::Gpkg {
        let columns: Vec<String> = [quoted(layer.shape)].into_iter().chain(layer.select).collect();
        let (columns, name) = (columns.join(", "), quoted(layer.name));
        sql = format!("SELECT {columns} FROM {name} AS {}", columns::SOURCE);
        args.extend(["-sql", &sql]);
    } else {
        args.extend(["-mapFieldType", "Time=String"]);
    }
    args.extend([COPY, layer.path]);
    formats::check_copy(format, &tools.gdal(&[format.driver(), "GPKG"], "ogr2ogr", &args)?)?;

    let spec = Spec {
        columns: layer.columns,
        row_column,
        shape_column,
        shape_name: match layer.shape {
            "" => "geometry".to_owned(),
            shape => shape.to_owned(),
        },
        crs: layer.crs,
    };
    let text = serde_json::to_vec(&spec).map_err(io::Error::from)?;
    write_new(&tools.work().join(SPEC), &text)?;
    tools.read::<()>(format, &[reader::GPKG_TABLE, COPY, SPEC, &name(number)])?;
    features::from_copy(tools, format, &spec, number)?;
    fs::remove_file(tools.work().join(COPY))?;
    fs::remove_file(tools.work().join(SPEC))?;
    Ok(())
}

/// Writes a file in `work/`, which a program in the sandbox can write to as well. Whatever it left
/// under the name is removed first, and a link is never followed, so this cannot write elsewhere.
fn write_new(path: &Path, content: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    File::options()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(content)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_link_that_a_program_left_is_replaced_and_not_followed() {
        let folder = tempfile::tempdir().unwrap();
        let (target, spec) = (folder.path().join("target"), folder.path().join("table.json"));
        fs::write(&target, "kept").unwrap();
        symlink(&target, &spec).unwrap();
        write_new(&spec, b"spec").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "kept");
        assert_eq!(fs::read_to_string(&spec).unwrap(), "spec");
    }
}
