//! What reads hostile files with our own code. It runs inside the sandbox, as a second process of
//! this program, so that a crash or a trick reaches no further than it would in GDAL.

mod csv;
mod parquet;

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::formats::Format;
use crate::job::{Failure, Tools};

/// Where the sandbox sees this program.
pub const PROGRAM: &str = "/geotrove-convert";

const COMMAND: &str = "read";
pub const SHAPEFILES: &str = "shapefiles";
pub const PARQUET_SIZE: &str = "parquet-size";
pub const CSV: &str = "csv";
pub const PARQUET: &str = "parquet";

/// The table of a CSV or GeoParquet file, in `work/`. A `.csvt` file beside it names the types.
pub const TABLE: &str = "read.csv";
/// The column of the table that holds the shapes.
const SHAPE: &str = "geom_wkt";
/// GDAL reads no more columns than this from a table.
const MOST_COLUMNS: usize = 2000;

#[derive(Serialize, Deserialize)]
pub struct Archive {
    pub shapefiles: Vec<String>,
    /// What the files of the shapefiles claim to unpack to.
    pub bytes: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Size {
    pub bytes: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Table {
    /// Every column of the original, with its type as GDAL names it.
    pub columns: Vec<(String, String)>,
    pub rows: i64,
    /// Rows without usable coordinates, which the table leaves out.
    pub skipped: Option<i64>,
    /// The kind of its shapes, as GDAL names it, or `Geometry` if they differ or nobody says.
    pub shape: String,
    /// The system of the original, as the owner is told it.
    pub crs: String,
    /// The same system, as `ogr2ogr -s_srs` takes it.
    pub system: String,
}

enum Refusal {
    /// The file is to blame.
    Reason(String),
    Io(io::Error),
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn refuse(reason: &str) -> Refusal {
    Refusal::Reason(reason.to_owned())
}

impl Tools {
    /// Runs a reader, which answers with what it found or why it refuses the file.
    pub fn read<T: DeserializeOwned>(&self, format: Format, args: &[&str]) -> Result<T, Failure> {
        let finished = self.run(PROGRAM, &[&[COMMAND], args].concat())?;
        let answer: Option<Result<T, String>> = finished.json().filter(|_| finished.code == 0);
        match answer {
            Some(Ok(found)) => Ok(found),
            Some(Err(reason)) => Err(Failure::refused(reason)),
            // It crashed, which a damaged file can bring about.
            None => Err(format.damaged()),
        }
    }
}

/// Gives the arguments of the reader, if this process is one.
pub fn command(args: &[String]) -> Option<&[String]> {
    match args {
        [_, first, rest @ ..] if first == COMMAND => Some(rest),
        _ => None,
    }
}

pub fn run(args: &[String]) -> io::Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [SHAPEFILES, source] => answer(shapefiles(source)),
        [PARQUET_SIZE, source] => answer(parquet::size(source)),
        [CSV, source, table] => answer(csv::read(source, table)),
        [PARQUET, source, table] => answer(parquet::read(source, table)),
        _ => Err(io::Error::other("unknown reader")),
    }
}

fn answer<T: Serialize>(found: Result<T, Refusal>) -> io::Result<()> {
    let found = match found {
        Ok(found) => Ok(found),
        Err(Refusal::Reason(reason)) => Err(reason),
        Err(Refusal::Io(error)) => return Err(error),
    };
    io::stdout().write_all(&serde_json::to_vec(&found)?)
}

/// Lists an archive from its table of contents, without unpacking anything. Names that could lead
/// elsewhere, and what macOS adds of its own, are left out.
fn shapefiles(source: &str) -> Result<Archive, Refusal> {
    let damaged = || refuse("This file is damaged or is not a zipped Shapefile");
    let mut archive = zip::ZipArchive::new(File::open(source)?).map_err(|_| damaged())?;
    let mut shapefiles = Vec::new();
    let mut sizes = Vec::new();
    for number in 0..archive.len() {
        let entry = archive.by_index_raw(number).map_err(|_| damaged())?;
        let name = entry.name().map_err(|_| damaged())?;
        let is_plain = !name.contains(['\\', '\0'])
            && name
                .split('/')
                .all(|part| !part.is_empty() && part != ".." && part != ".")
            && !name.starts_with("__MACOSX/")
            && !name.rsplit('/').next().is_some_and(|file| file.starts_with("._"));
        let Some((stem, ending)) = name.rsplit_once('.').filter(|_| is_plain) else {
            continue;
        };
        if ["shp", "shx", "dbf"]
            .iter()
            .any(|part| ending.eq_ignore_ascii_case(part))
        {
            sizes.push((stem.to_owned(), entry.size()));
        }
        if ending.eq_ignore_ascii_case("shp") {
            shapefiles.push(name.to_string());
        }
    }
    shapefiles.sort_unstable();
    let stems: HashSet<&str> = shapefiles
        .iter()
        .filter_map(|name| Some(name.rsplit_once('.')?.0))
        .collect();
    let bytes = sizes
        .iter()
        .filter(|(stem, _)| stems.contains(stem.as_str()))
        .fold(0_u64, |sum, (_, size)| sum.saturating_add(*size));
    Ok(Archive { shapefiles, bytes })
}

/// Gives every column a name of its own, which is not that of the shapes.
fn names(given: impl Iterator<Item = String>) -> Result<Vec<String>, Refusal> {
    let mut taken = HashSet::from([SHAPE.to_owned()]);
    let mut names = Vec::new();
    for (number, name) in given.enumerate() {
        if number >= MOST_COLUMNS - 1 {
            return Err(refuse("This file has too many columns"));
        }
        let name = if name.is_empty() {
            format!("field_{}", number + 1)
        } else {
            name
        };
        // GDAL takes columns with these names for shapes.
        let lower = name.to_lowercase();
        let name = if lower == "wkt" || lower.starts_with("_wkt") {
            format!("{}_text", name.trim_start_matches('_'))
        } else {
            name
        };
        let mut unique = name.clone();
        let mut copy = 1;
        // GDAL takes no notice of case.
        while !taken.insert(unique.to_lowercase()) {
            copy += 1;
            unique = format!("{name}_{copy}");
        }
        names.push(unique);
    }
    Ok(names)
}

/// Writes a table that GDAL reads, one row after another.
struct Writer(::csv::Writer<File>);

impl Writer {
    fn create(path: &str, columns: &[(&str, &str)]) -> io::Result<Self> {
        let types: Vec<&str> = ["WKT"]
            .into_iter()
            .chain(columns.iter().map(|(_, kind)| *kind))
            .collect();
        std::fs::write(format!("{path}t"), types.join(",") + "\n")?;
        let mut writer = Self(::csv::Writer::from_path(path).map_err(io::Error::other)?);
        writer.row([SHAPE].into_iter().chain(columns.iter().map(|(name, _)| *name)))?;
        Ok(writer)
    }

    fn row<'a>(&mut self, values: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
        // The text of the error tells the runner whether the disk was full.
        self.0
            .write_record(values)
            .map_err(|error| io::Error::other(error.to_string()))
    }

    fn finish(mut self) -> io::Result<()> {
        self.0.flush()
    }
}
