//! The shapes of each layer as FlatGeobuf in longitude and latitude, with an index by area, and one shape for each row
//! of the attribute table. Unlike the copy for the map, it splits no shape.

use std::fs;

use crate::formats::{self, Format};
use crate::job::{Failure, Tools};
use crate::reader::{self, geoparquet::free_name};
use crate::table::{self, Spec};
use crate::vector::quoted;

/// The name of the shapes of layer `number` of the map, in `work/`.
pub fn name(number: usize) -> String {
    format!("features-{number}.fgb")
}

/// The name of the list that says where each row is in that file.
pub fn rows_name(number: usize) -> String {
    format!("features-{number}.rows")
}

const WRITTEN: &[&str] = &[
    "-f",
    "FlatGeobuf",
    "-t_srs",
    "EPSG:4326",
    "-dim",
    "XY",
    // Accepts layers that mix kinds of shapes, and straightens curves.
    "-nlt",
    "GEOMETRY",
    "-nlt",
    "CONVERT_TO_LINEAR",
    "-unsetFid",
];

/// From the copy of a layer that the attribute table is made from, so that both number the rows alike.
pub fn from_copy(tools: &Tools, format: Format, spec: &Spec, number: usize) -> Result<(), Failure> {
    // Selected by its own name, the number would be the key of the features and not a column of them.
    let taken = spec
        .columns
        .iter()
        .map(|(name, ..)| name.as_str())
        .chain([spec.row_column.as_str()]);
    let number_column = free_name(&spec.row_column, taken);
    let (row, shape) = (quoted(&spec.row_column), quoted(&spec.shape_column));
    let numbered = [shape.clone(), format!("{row} + 0 AS {}", quoted(&number_column))];
    let columns = spec.columns.iter().map(|(name, ..)| quoted(name));
    let columns: Vec<String> = numbered.into_iter().chain(columns).collect();
    let sql = format!(
        "SELECT {} FROM t WHERE {shape} IS NOT NULL AND NOT ST_IsEmpty({shape})",
        columns.join(", ")
    );
    let features = name(number);
    let args = [&["-if", "GPKG"], WRITTEN, &["-sql", &sql, &features, table::COPY]].concat();
    formats::check_copy(format, &tools.run("ogr2ogr", &args)?)?;
    index(tools, number)
}

/// From a CSV or GeoParquet upload, which is read again with the number of each row.
pub fn from_upload(tools: &Tools, format: Format, number: usize) -> Result<(), Failure> {
    let Some(input) = formats::read_table(tools, format, true)?.pop() else {
        return Err(Failure::refused("This file has nothing to show on a map"));
    };
    let features = name(number);
    let mut args = format.open_options().to_vec();
    args.extend(WRITTEN);
    if let Some(system) = input.system() {
        args.extend(["-s_srs", system]);
    }
    // A box around everything leaves out empty shapes, at which FlatGeobuf breaks.
    args.extend(["-spat", "-1e300", "-1e300", "1e300", "1e300"]);
    args.extend(["-where", "OGR_GEOMETRY IS NOT NULL", "-mapFieldType", "Time=String"]);
    args.extend([features.as_str(), reader::TABLE]);
    formats::check_copy(format, &tools.run("ogr2ogr", &args)?)?;
    fs::remove_file(tools.work().join(reader::TABLE))?;
    index(tools, number)
}

/// Lists where each row is, and checks that the file can be read at all.
fn index(tools: &Tools, number: usize) -> Result<(), Failure> {
    // Without rows with a shape, GDAL writes an empty file, but such a layer is not on the map.
    let (features, table, rows) = (name(number), table::name(number), rows_name(number));
    let format = Format::Gpkg;
    tools.read::<()>(format, &[reader::INDEX_ROWS, &features, &table, &rows])
}
