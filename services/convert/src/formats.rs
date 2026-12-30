//! The formats a job may name, and what each holds that can be drawn.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::job::{Failure, Tools};
use crate::reader::{self, Archive, Measure, Table};
use crate::sandbox::Finished;
use crate::vector::{self, Input};

/// More shapefiles in one archive would make a map with more layers than anyone can use.
const MOST_SHAPEFILES: usize = 100;

/// How GDAL opens the table that was made from a CSV or GeoParquet file. It is told what the
/// header is and what separates its columns, because it would guess both from the column names.
const TABLE_OPTIONS: &[&str] = &[
    "-if",
    "CSV",
    "-oo",
    "HEADERS=YES",
    "-oo",
    "SEPARATOR=COMMA",
    "-oo",
    "GEOM_POSSIBLE_NAMES=geom_wkt",
    "-oo",
    "KEEP_GEOM_COLUMNS=NO",
    "-oo",
    "EMPTY_STRING_AS_NULL=YES",
    "-oo",
    "MAX_LINE_SIZE=-1",
];

/// About as many tiles as the deepest zoom level of a map and those above it have together.
const MOST_TILES: u64 = 100_000;

/// Uploads rarely shrink to less than this, so an archive that claims more is not believed.
const MOST_EXPANSION: u64 = 20;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Geotiff,
    Gpkg,
    Shapefile,
    Geojson,
    Csv,
    Parquet,
    Netcdf,
    Xlsx,
    Ods,
}

impl Format {
    pub fn damaged(self) -> Failure {
        let name = match self {
            Self::Geotiff => "GeoTIFF",
            Self::Gpkg => "GeoPackage",
            Self::Shapefile => "zip archive",
            Self::Geojson => "GeoJSON file",
            Self::Csv => "CSV file",
            Self::Parquet => "Parquet file",
            Self::Netcdf => "NetCDF file",
            Self::Xlsx => "Excel spreadsheet",
            Self::Ods => "OpenDocument spreadsheet",
        };
        Failure::refused(format!("This file is damaged or is not a {name}"))
    }

    /// The name under which the worker stores the original.
    pub fn source(self) -> &'static str {
        match self {
            Self::Geotiff => "source.tif",
            Self::Gpkg => "source.gpkg",
            Self::Shapefile => "source.zip",
            Self::Geojson => "source.geojson",
            Self::Csv => "source.csv",
            Self::Parquet => "source.parquet",
            Self::Netcdf => "source.nc",
            Self::Xlsx => "source.xlsx",
            Self::Ods => "source.ods",
        }
    }

    /// CSV and GeoParquet are read by our own code first, which leaves a table that GDAL reads.
    pub fn is_table(self) -> bool {
        matches!(self, Self::Csv | Self::Parquet)
    }

    /// The one driver that opens an upload of this format, or the table that was made from it.
    pub fn driver(self) -> &'static str {
        self.open_options()[1]
    }

    /// How GDAL opens what it reads for this format, with the driver first.
    pub fn open_options(self) -> &'static [&'static str] {
        match self {
            Self::Geotiff => &["-if", "GTiff"],
            Self::Gpkg => &["-if", "GPKG"],
            Self::Shapefile => &["-if", "ESRI Shapefile"],
            // Dates stay as the file writes them.
            Self::Geojson => &[
                "-if",
                "GeoJSON",
                "-oo",
                "ARRAY_AS_STRING=YES",
                "-oo",
                "DATE_AS_STRING=YES",
            ],
            Self::Csv | Self::Parquet => TABLE_OPTIONS,
            Self::Netcdf => &["-if", "netCDF"],
            // GDAL never opens a spreadsheet, and no driver has this name.
            Self::Xlsx | Self::Ods => &["-if", "none"],
        }
    }
}

pub struct Found {
    /// A guess at the size of the map, because nothing is known before the work is done.
    pub bytes: u64,
    /// Empty for a table, which is read only once there is room for it.
    pub inputs: Vec<Input>,
}

/// Looks at an upload without reading its rows into new files.
pub fn find(tools: &Tools, format: Format) -> Result<Found, Failure> {
    let source = format!("/source/{}", format.source());
    let size = std::fs::metadata(tools.source().join(format.source()))?.len();
    // What a compressed file unpacks to, as far as that is believable.
    let unpacked = |claimed: u64| claimed.clamp(size, size.saturating_mul(MOST_EXPANSION));
    let (bytes, inputs) = match format {
        Format::Geotiff | Format::Netcdf | Format::Xlsx | Format::Ods => {
            return Err(std::io::Error::other("this format makes no map").into());
        }
        Format::Gpkg | Format::Geojson => (size.saturating_mul(5), vector::inputs(tools, format, &source, &[])?),
        Format::Shapefile => {
            let archive: Archive = tools.read(format, &[reader::SHAPEFILES, &source])?;
            // GDAL takes a name without a flag for the old DOS encoding.
            let config: &'static [&'static str] = match archive.utf8_names {
                true => &["--config", "CPL_ZIP_ENCODING", "UTF-8"],
                false => &[],
            };
            let inputs = shapefiles(tools, &source, &archive.shapefiles, config)?;
            (unpacked(archive.bytes).saturating_mul(5), inputs)
        }
        Format::Csv | Format::Parquet => {
            let command = match format {
                Format::Csv => reader::CSV_SIZE,
                _ => reader::PARQUET_SIZE,
            };
            let table: Measure = tools.read(format, &[command, &source])?;
            (table_bytes(size, &table), Vec::new())
        }
    };
    Ok(Found { bytes, inputs })
}

/// Room for a table and its map. Short rows take far more on a map than in a file, and Parquet
/// writes a repeated value only once, so this counts what was read and not what was uploaded.
fn table_bytes(source: u64, table: &Measure) -> u64 {
    // Much of it is for the shapes that are searched by area, which GDAL writes twice over before they are sorted.
    let each_row = 200 + 20 * table.columns;
    // Each tile names every column again. Points that lie far apart get a tile of their own at most
    // zoom levels.
    let tiles = table.rows.saturating_mul(15).min(MOST_TILES);
    let each_tile = table.names.saturating_add(16 * table.columns);
    let read = table
        .bytes
        .saturating_mul(3)
        .saturating_add(table.rows.saturating_mul(each_row))
        .saturating_add(tiles.saturating_mul(each_tile));
    read.max(source.saturating_mul(5))
}

const UNREADABLE_TEXT: &str =
    "This file has text that cannot be read. Check that its .cpg file names the right encoding";

/// Why the copy that `ogr2ogr` made of an upload cannot be used.
pub fn check_copy(format: Format, copy: &Finished) -> Result<(), Failure> {
    // GDAL drops the bytes that are not part of the encoding a shapefile names, and only warns.
    let dropped = format == Format::Shapefile && copy.errors.contains("couldn't be converted correctly");
    // Newer GDAL refuses text that is not UTF-8 itself.
    if dropped || copy.errors.contains("is not a valid UTF-8 string") {
        return Err(Failure::refused(match format {
            Format::Shapefile => UNREADABLE_TEXT,
            // Nothing else has a file that names its encoding.
            _ => "This file has text that is not valid UTF-8",
        }));
    }
    // GDAL reads such a date as the first day of 1970 or as none, and only warns.
    let dates = ["Invalid content for record", "Unexpected data type for record"];
    if format == Format::Gpkg && dates.iter().any(|warning| copy.errors.contains(warning)) {
        return Err(Failure::refused("This file has a date or time that cannot be read"));
    }
    if copy.code != 0 {
        return Err(Failure::refused(
            "This file is damaged or has shapes that cannot be placed on the map",
        ));
    }
    Ok(())
}

/// Older GDAL keeps the bytes of text in an encoding it does not know, which would show as other
/// letters. So this looks at what it made of the attributes in `file`.
pub fn check_text(tools: &Tools, file: &str) -> Result<(), Failure> {
    const TEXT: &str = "text.csv";
    let format = Format::Shapefile;
    if tools
        .gdal(
            &["FlatGeobuf", "CSV"],
            "ogr2ogr",
            &["-if", "FlatGeobuf", "-f", "CSV", TEXT, file],
        )?
        .code
        != 0
    {
        return Err(format.damaged());
    }
    let is_utf8: bool = tools.read(format, &[reader::UTF_8, TEXT])?;
    std::fs::remove_file(tools.work().join(TEXT))?;
    if !is_utf8 {
        return Err(Failure::refused(UNREADABLE_TEXT));
    }
    Ok(())
}

/// One layer for each shapefile, named after it, or after its path where names repeat.
fn shapefiles(
    tools: &Tools,
    archive: &str,
    names: &[String],
    config: &'static [&'static str],
) -> Result<Vec<Input>, Failure> {
    if names.is_empty() {
        return Err(Failure::refused(
            "This archive holds no file that can become a map. Zip a GeoTIFF, NetCDF, GeoPackage or GeoJSON file, or the .shp, .shx, .dbf and .prj files of a shapefile, and upload that",
        ));
    }
    if names.len() > MOST_SHAPEFILES {
        return Err(Failure::refused("This archive holds more than 100 shapefiles"));
    }
    let without_ending = |name: &str| name[..name.len() - ".shp".len()].to_owned();
    let stem = |name: &str| without_ending(name.rsplit('/').next().unwrap_or(name));
    let mut inputs = Vec::new();
    for name in names {
        let is_repeated = names.iter().filter(|other| stem(other) == stem(name)).count() > 1;
        let layer = if is_repeated { without_ending(name) } else { stem(name) };
        // The braces keep GDAL from looking for further archives inside the name.
        let path = format!("/vsizip/{{{archive}}}/{name}");
        for mut input in vector::inputs(tools, Format::Shapefile, &path, config)? {
            input.name.clone_from(&layer);
            inputs.push(input);
        }
    }
    Ok(inputs)
}

const NO_DEGREES: &str =
    "No row of this file has coordinates in degrees. Longitude runs from -180 to 180, latitude from -90 to 90";
/// More columns than this, or longer names, are not offered to choose from.
const MOST_COLUMNS_TO_CHOOSE: usize = 500;
const LONGEST_COLUMN_TO_CHOOSE: usize = 200;

/// Adds the names of the columns to a refusal that another choice of columns may answer.
pub fn with_columns(tools: &Tools, format: Format, failure: Failure) -> Failure {
    let Failure::Refused(reason) = failure else {
        return failure;
    };
    if ![reader::NO_COORDINATES, NO_DEGREES].contains(&reason.as_str()) {
        return Failure::Refused(reason);
    }
    match choosable_columns(tools, format) {
        Ok(columns) if !columns.is_empty() => Failure::Unplaced { reason, columns },
        Ok(_) => Failure::Refused(reason),
        Err(failure) => failure,
    }
}

/// The names from which an owner can choose columns of coordinates, or none if there is no choice.
pub fn choosable_columns(tools: &Tools, format: Format) -> Result<Vec<String>, Failure> {
    let command = match format {
        Format::Csv => reader::CSV_COLUMNS,
        _ => reader::PARQUET_COLUMNS,
    };
    let source = format!("/source/{}", format.source());
    let mut columns: Vec<String> = match tools.read(format, &[command, &source]) {
        Ok(columns) => columns,
        // The file is to blame, so there is no choice. A fault of the system is tried again.
        Err(Failure::Refused(_) | Failure::TooLarge) => return Ok(Vec::new()),
        Err(failure) => return Err(failure),
    };
    // A name with a zero byte cannot be given back to a program, and of equal names only one can be chosen.
    let mut seen = HashSet::new();
    columns.retain(|name| {
        !name.is_empty()
            && name.chars().count() <= LONGEST_COLUMN_TO_CHOOSE
            && !name.contains('\0')
            && seen.insert(name.clone())
    });
    if !(2..=MOST_COLUMNS_TO_CHOOSE).contains(&columns.len()) {
        columns.clear();
    }
    Ok(columns)
}

/// Turns a CSV or GeoParquet upload into a table of text in `work/`, which GDAL reads.
pub fn read_table(tools: &Tools, format: Format, numbered: bool) -> Result<Vec<Input>, Failure> {
    let source = format!("/source/{}", format.source());
    let command = match format {
        Format::Csv => reader::CSV,
        _ => reader::PARQUET,
    };
    let mut args = vec![command, &source, reader::TABLE];
    args.extend(numbered.then_some(reader::NUMBERED));
    let table: Table = tools.read(format, &args)?;
    if table.rows > 0 && table.skipped == Some(table.rows) {
        return Err(Failure::refused(NO_DEGREES));
    }
    if table.rows == 0 {
        return Ok(Vec::new());
    }
    Ok(vec![Input::table(table)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_shapefile_is_sent_to_its_cpg_file() {
        let reason = |format| {
            let copy = Finished {
                code: 1,
                output: Vec::new(),
                errors: "ERROR 1: ICreateFeature: String 'x' is not a valid UTF-8 string".to_owned(),
            };
            match check_copy(format, &copy) {
                Err(Failure::Refused(reason)) => reason,
                _ => panic!("not refused"),
            }
        };
        assert!(reason(Format::Shapefile).contains(".cpg"));
        assert_eq!(reason(Format::Gpkg), "This file has text that is not valid UTF-8");
    }
}
