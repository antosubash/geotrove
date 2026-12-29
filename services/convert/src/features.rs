//! The shapes of each layer as FlatGeobuf in longitude and latitude, with an index by area, and one shape for each row
//! of the attribute table. Unlike the copy for the map, it splits no shape.

use std::fs;

use crate::formats::{self, Format};
use crate::job::{Failure, Tools};
use crate::reader::{self, FEATURES_LAYER};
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
    let shape = quoted(&spec.shape_column);
    // The number of the row comes first. Selected by itself, the key would be no column of the features.
    let columns: String = (1..=spec.columns.len()).map(|column| format!(", c{column}")).collect();
    let sql = format!(
        "SELECT {shape}, fid + 0 AS c0{columns} FROM {FEATURES_LAYER} \
         WHERE {shape} IS NOT NULL AND NOT ST_IsEmpty({shape})"
    );
    let features = name(number);
    let args = [&["-if", "GPKG"], WRITTEN, &["-sql", &sql, &features, table::COPY]].concat();
    formats::check_copy(format, &tools.gdal(&["GPKG", "FlatGeobuf"], "ogr2ogr", &args)?)?;
    index(tools, number)
}

/// From a CSV or GeoParquet upload, which is read again with the number of each row.
pub fn from_upload(tools: &Tools, format: Format, number: usize) -> Result<(), Failure> {
    let Some(input) = formats::read_table(tools, format, true)?.pop() else {
        return Err(Failure::refused("This file has nothing to show on a map"));
    };
    let features = name(number);
    let mut args = format.open_options().to_vec();
    // The number of the row is one column more than GDAL reads from a table by itself.
    args.extend(["--config", "OGR_CSV_MAX_FIELD_COUNT", "2100"]);
    args.extend(WRITTEN);
    if let Some(system) = input.system() {
        args.extend(["-s_srs", system]);
    }
    // A box around everything leaves out empty shapes, at which FlatGeobuf breaks.
    args.extend(["-spat", "-1e300", "-1e300", "1e300", "1e300"]);
    args.extend(["-where", "OGR_GEOMETRY IS NOT NULL", "-mapFieldType", "Time=String"]);
    args.extend([features.as_str(), reader::TABLE]);
    formats::check_copy(format, &tools.gdal(&[format.driver(), "FlatGeobuf"], "ogr2ogr", &args)?)?;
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
