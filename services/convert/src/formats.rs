//! The formats a job may name, and what each holds that can be drawn.

use serde::Deserialize;

use crate::job::{Failure, Tools};
use crate::reader::{self, Archive, Size, Table};
use crate::vector::{self, Input};

/// More shapefiles in one archive would make a map with more layers than anyone can use.
const MOST_SHAPEFILES: usize = 100;

/// Uploads rarely shrink to less than this, so an archive that claims more is not believed.
const MOST_EXPANSION: u64 = 20;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Geotiff,
    Gpkg,
    Shapefile,
    Geojson,
    Csv,
    Parquet,
}

impl Format {
    pub fn damaged(self) -> Failure {
        let name = match self {
            Self::Geotiff => "GeoTIFF",
            Self::Gpkg => "GeoPackage",
            Self::Shapefile => "zipped Shapefile",
            Self::Geojson => "GeoJSON file",
            Self::Csv => "CSV file",
            Self::Parquet => "GeoParquet file",
        };
        Failure::refused(format!("This file is damaged or is not a {name}"))
    }

    /// The name under which the worker stores the original.
    fn source(self) -> &'static str {
        match self {
            Self::Geotiff => "source.tif",
            Self::Gpkg => "source.gpkg",
            Self::Shapefile => "source.zip",
            Self::Geojson => "source.geojson",
            Self::Csv => "source.csv",
            Self::Parquet => "source.parquet",
        }
    }

    /// CSV and GeoParquet are read by our own code first, which leaves a table that GDAL reads.
    pub fn is_table(self) -> bool {
        matches!(self, Self::Csv | Self::Parquet)
    }

    /// How GDAL opens what it reads for this format. Only these drivers ever see an upload.
    pub fn open_options(self) -> &'static [&'static str] {
        match self {
            Self::Geotiff => &["-if", "GTiff"],
            Self::Gpkg => &["-if", "GPKG"],
            Self::Shapefile => &["-if", "ESRI Shapefile"],
            Self::Geojson => &["-if", "GeoJSON", "-oo", "ARRAY_AS_STRING=YES"],
            Self::Csv | Self::Parquet => &[
                "-if",
                "CSV",
                "-oo",
                "GEOM_POSSIBLE_NAMES=geom_wkt",
                "-oo",
                "KEEP_GEOM_COLUMNS=NO",
                "-oo",
                "EMPTY_STRING_AS_NULL=YES",
                "-oo",
                "MAX_LINE_SIZE=-1",
            ],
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
    let (size, inputs) = match format {
        Format::Geotiff => return Err(std::io::Error::other("a GeoTIFF is no vector file").into()),
        Format::Gpkg | Format::Geojson => (size, vector::inputs(tools, format, &source)?),
        Format::Shapefile => {
            let archive: Archive = tools.read(format, &[reader::SHAPEFILES, &source])?;
            (
                unpacked(archive.bytes),
                shapefiles(tools, &source, &archive.shapefiles)?,
            )
        }
        Format::Parquet => {
            let parquet: Size = tools.read(format, &[reader::PARQUET_SIZE, &source])?;
            (unpacked(parquet.bytes), Vec::new())
        }
        Format::Csv => (size, Vec::new()),
    };
    Ok(Found {
        bytes: size.saturating_mul(5),
        inputs,
    })
}

/// One layer for each shapefile, named after it, or after its path where names repeat.
fn shapefiles(tools: &Tools, archive: &str, names: &[String]) -> Result<Vec<Input>, Failure> {
    if names.is_empty() {
        return Err(Failure::refused("This archive holds no shapefile"));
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
        for mut input in vector::inputs(tools, Format::Shapefile, &path)? {
            input.name.clone_from(&layer);
            inputs.push(input);
        }
    }
    Ok(inputs)
}

/// Turns a CSV or GeoParquet upload into a table of text in `work/`, which GDAL reads.
pub fn read_table(tools: &Tools, format: Format) -> Result<Vec<Input>, Failure> {
    let source = format!("/source/{}", format.source());
    let command = match format {
        Format::Csv => reader::CSV,
        _ => reader::PARQUET,
    };
    let table: Table = tools.read(format, &[command, &source, reader::TABLE])?;
    if table.rows <= table.skipped.unwrap_or(0) {
        return Ok(Vec::new());
    }
    Ok(vec![Input::table(table)])
}
