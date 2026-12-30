//! What reads hostile files with our own code. It runs inside the sandbox, as a second process of
//! this program, so that a crash or a trick reaches no further than it would in GDAL.

pub mod archive;
mod csv;
pub mod finder;
mod geopackage;
pub mod geoparquet;
mod parquet;
pub mod photos;
mod rows;
pub mod spreadsheet;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::sync::OnceLock;

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::formats::Format;
use crate::job::{Failure, Tools};
use crate::table;

/// Where the sandbox sees this program.
pub const PROGRAM: &str = "/geotrove-convert";

const COMMAND: &str = "read";
pub const SHAPEFILES: &str = "shapefiles";
pub const FIND_MAP: &str = "find-map";
pub const UNPACK_MAP: &str = "unpack-map";
pub const CSV_SIZE: &str = "csv-size";
pub const PARQUET_SIZE: &str = "parquet-size";
pub const CSV: &str = "csv";
pub const PARQUET: &str = "parquet";
pub const CSV_TABLE: &str = "csv-table";
pub const PARQUET_TABLE: &str = "parquet-table";
/// As `PARQUET_SIZE`, also of a file without places.
pub const PARQUET_ANY_SIZE: &str = "parquet-any-size";
pub const CSV_PLAIN: &str = "csv-plain";
pub const PARQUET_PLAIN: &str = "parquet-plain";
pub const SHEETS_SIZE: &str = "sheets-size";
pub const SHEETS: &str = "sheets";
pub const CSV_COLUMNS: &str = "csv-columns";
pub const PARQUET_COLUMNS: &str = "parquet-columns";
/// Before a command: the two columns after it hold longitude and latitude, whatever they are called.
const POINTS: &str = "points";
/// The columns that the owner chose. A reader is a process of its own, which reads one file.
static CHOSEN: OnceLock<[String; 2]> = OnceLock::new();
pub const GPKG_TABLE: &str = "gpkg-table";
pub const UTF_8: &str = "utf-8";
pub const INDEX_ROWS: &str = "index-rows";
pub const LIST_PHOTOS: &str = "list-photos";
pub const UNPACK_PHOTOS: &str = "unpack-photos";
pub const CLEAN_PHOTO: &str = "clean-photo";
pub const COVER_PHOTO: &str = "cover-photo";
pub const FIND_AREAS: &str = "find-areas";

/// The table of a CSV or GeoParquet file, in `work/`. A `.csvt` file beside it names the types.
pub const TABLE: &str = "read.csv";
/// Asks for a table of which each row says which row of the original it is, from 1.
pub const NUMBERED: &str = "numbered";
/// The layer in the copy of a GeoPackage that the shapes are written from.
pub const FEATURES_LAYER: &str = "f";
/// The column of the table that holds the shapes.
const SHAPE: &str = "geom_wkt";
/// GDAL reads no more columns than this from a table.
const MOST_COLUMNS: usize = 2000;
/// A damaged file can ask for any amount of memory, which must not be taken from other jobs.
const MOST_MEMORY: u64 = 2 << 30;
/// The largest model takes under 3 GB. This also counts what is set aside but never used.
const MOST_MEMORY_FOR_MODELS: u64 = 8 << 30;
const OUT_OF_MEMORY: &str = "This file needs more memory to read than the converter has";

#[derive(Serialize, Deserialize)]
pub struct Archive {
    pub shapefiles: Vec<String>,
    /// What the files of the shapefiles claim to unpack to.
    pub bytes: u64,
    /// Whether a name is in UTF-8, which the archive may leave unsaid.
    pub utf8_names: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Measure {
    pub rows: u64,
    pub columns: u64,
    /// The length of all column names together.
    pub names: u64,
    /// The size of all values as text.
    pub bytes: u64,
    /// Rows with a place, or nothing if the file has neither shapes nor columns of coordinates.
    #[serde(default)]
    pub placed: Option<u64>,
}

/// The names that the columns of coordinates go by, in any case. The first that a table has wins.
const LONGITUDES: [&str; 6] = ["longitude", "lon", "long", "lng", "centroid_x", "x"];
const LATITUDES: [&str; 4] = ["latitude", "lat", "centroid_y", "y"];
pub const NO_COORDINATES: &str =
    "This file has no coordinate columns. Name them longitude and latitude, lon and lat, or x and y";

/// The columns of the longitude and of the latitude.
fn coordinates(names: &[String]) -> Option<(usize, usize)> {
    if let Some([longitude, latitude]) = CHOSEN.get() {
        let find = |wanted: &String| names.iter().position(|name| name == wanted);
        return find(longitude).zip(find(latitude));
    }
    let find = |wanted: &[&str]| {
        let is = |wanted: &&str| names.iter().position(|name| name.eq_ignore_ascii_case(wanted));
        wanted.iter().find_map(is)
    };
    find(&LONGITUDES).zip(find(&LATITUDES))
}

/// A place on the Earth, if both numbers are degrees of one.
fn degrees(longitude: Option<f64>, latitude: Option<f64>) -> Option<(f64, f64)> {
    let longitude = longitude.filter(|degrees| degrees.abs() <= 180.0)?;
    Some((longitude, latitude.filter(|degrees| degrees.abs() <= 90.0)?))
}

/// A point in WKB: little-endian, type 1, longitude, latitude.
fn wkb((x, y): (f64, f64)) -> Vec<u8> {
    let mut shape = vec![1, 1, 0, 0, 0];
    shape.extend(x.to_le_bytes());
    shape.extend(y.to_le_bytes());
    shape
}

#[derive(Serialize, Deserialize)]
pub struct Table {
    /// Every column of the original, with its type as GDAL names it.
    pub columns: Vec<(String, String)>,
    pub rows: i64,
    /// Rows without usable coordinates, which the table leaves out.
    pub skipped: Option<i64>,
    /// The columns of longitude and latitude that the points are made from, if they are.
    pub coordinates: Option<[String; 2]>,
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
        self.read_or(|| format.damaged(), args)
    }

    /// `damaged` is the answer about a file at which the reader crashes.
    pub fn read_or<T: DeserializeOwned>(&self, damaged: impl FnOnce() -> Failure, args: &[&str]) -> Result<T, Failure> {
        let chosen = self.chosen().map(|[longitude, latitude]| [POINTS, longitude, latitude]);
        let chosen = chosen.as_ref().map_or(&[][..], |chosen| chosen);
        let finished = self.run(PROGRAM, &[&[COMMAND], chosen, args].concat())?;
        let answer: Option<Result<T, String>> = finished.json().filter(|_| finished.code == 0);
        if finished.errors.contains("memory allocation") {
            return Err(Failure::refused(OUT_OF_MEMORY));
        }
        match answer {
            Some(Ok(found)) => Ok(found),
            Some(Err(reason)) => Err(Failure::refused(reason)),
            // It crashed, which a damaged file can bring about.
            None => Err(damaged()),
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
    // A lower limit that is already set stays.
    let already = getrlimit(Resource::As);
    let memory = match args.first() {
        Some(first) if first == FIND_AREAS => MOST_MEMORY_FOR_MODELS,
        _ => MOST_MEMORY,
    };
    let most = |limit: Option<u64>| Some(limit.map_or(memory, |limit| limit.min(memory)));
    let limit = Rlimit {
        current: most(already.current),
        maximum: most(already.maximum),
    };
    setrlimit(Resource::As, limit)?;
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let [POINTS, longitude, latitude, ..] = args[..] {
        // Nothing else sets it, so this cannot fail.
        let _ = CHOSEN.set([longitude.to_owned(), latitude.to_owned()]);
        args.drain(..3);
    }
    match args[..] {
        [SHAPEFILES, source] => answer(shapefiles(source)),
        [FIND_MAP, source] => answer(archive::find(source)),
        [UNPACK_MAP, source, folder] => answer(archive::unpack(source, folder)),
        [UTF_8, table] => answer(is_utf8(table)),
        [CSV_SIZE, source] => answer(csv::measure(source)),
        [PARQUET_SIZE, source] => answer(parquet::measure(source, false)),
        [PARQUET_ANY_SIZE, source] => answer(parquet::measure(source, true)),
        [CSV, source, table] => answer(csv::read(source, table, false)),
        [PARQUET, source, table] => answer(parquet::read(source, table, false)),
        [CSV, source, table, NUMBERED] => answer(csv::read(source, table, true)),
        [PARQUET, source, table, NUMBERED] => answer(parquet::read(source, table, true)),
        [INDEX_ROWS, features, table, list] => answer(rows::index(features, table, list)),
        [CSV_TABLE, source, table] => answer(csv::table(source, table)),
        [PARQUET_TABLE, source, table] => answer(parquet::table(source, table)),
        [CSV_PLAIN, source, table] => answer(csv::plain(source, table)),
        [PARQUET_PLAIN, source, table] => answer(parquet::plain(source, table)),
        [SHEETS_SIZE, source] => answer(spreadsheet::measure(source)),
        [SHEETS, source] => answer(spreadsheet::tables(source, table::name)),
        [CSV_COLUMNS, source] => answer(csv::columns(source)),
        [PARQUET_COLUMNS, source] => answer(parquet::names_of(source)),
        [GPKG_TABLE, copy, spec, table] => answer(geopackage::read(copy, spec, table)),
        [LIST_PHOTOS, source] => answer(photos::list(source)),
        [UNPACK_PHOTOS, source, folder] => answer(photos::unpack(source, folder)),
        [CLEAN_PHOTO, folder] => answer(photos::clean(folder)),
        [COVER_PHOTO, photo, areas, folder] => answer(photos::cover(photo, areas, folder)),
        [FIND_AREAS, photo, models] => answer(finder::find(photo, models)),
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
    let damaged = || refuse("This file is damaged or is not a zip archive");
    let mut archive = zip::ZipArchive::new(File::open(source)?).map_err(|_| damaged())?;
    let mut shapefiles = Vec::new();
    let mut parts = HashMap::new();
    let mut utf8_names = false;
    for number in 0..archive.len() {
        let entry = archive.by_index_raw(number).map_err(|_| damaged())?;
        let stored = entry.name().map_err(|_| damaged())?;
        let Some(name) = plain_name(&stored) else {
            continue;
        };
        let Some((stem, ending)) = name.rsplit_once('.') else {
            continue;
        };
        let ending = ending.to_ascii_lowercase();
        if ["shp", "shx", "dbf"].contains(&ending.as_str()) {
            parts.insert((stem.to_owned(), ending.clone()), entry.size());
        }
        if ending == "shp" {
            utf8_names |= !stored.is_ascii() && stored.as_bytes() == entry.name_raw();
            shapefiles.push(name);
        }
    }
    shapefiles.sort_unstable();
    // Both slashes can name one file.
    shapefiles.dedup();
    let mut bytes = 0_u64;
    for name in &shapefiles {
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        let part = |ending: &str| parts.get(&(stem.to_owned(), ending.to_owned()));
        for size in ["shp", "shx", "dbf"].into_iter().filter_map(part) {
            bytes = bytes.saturating_add(*size);
        }
    }
    Ok(Archive {
        shapefiles,
        bytes,
        utf8_names,
    })
}

/// The name of an entry, unless it could lead elsewhere or is something that macOS adds of its own.
fn plain_name(stored: &str) -> Option<String> {
    // Some Windows tools write folders with a backslash. GDAL shows those with a slash, so
    // the checks here must see the same path as GDAL does.
    let name = stored.replace('\\', "/");
    let is_plain = !name.contains('\0')
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != ".." && part != ".")
        && !name.starts_with("__MACOSX/")
        && !name.rsplit('/').next().is_some_and(|file| file.starts_with("._"));
    is_plain.then_some(name)
}

/// Whether all text in a table is UTF-8. GDAL turns the encodings it knows into that, and leaves
/// the bytes of the others as they are, so this needs no list of names.
fn is_utf8(table: &str) -> Result<bool, Refusal> {
    let mut table = BufReader::new(File::open(table)?);
    // The first bytes of a character whose rest is still to come.
    let mut left = Vec::new();
    loop {
        let read = table.fill_buf()?;
        if read.is_empty() {
            return Ok(left.is_empty());
        }
        let length = read.len();
        left.extend_from_slice(read);
        table.consume(length);
        match std::str::from_utf8(&left) {
            Ok(_) => left.clear(),
            Err(error) if error.error_len().is_none() => _ = left.drain(..error.valid_up_to()),
            Err(_) => return Ok(false),
        }
    }
}

/// Gives every column a name of its own, which is not that of the shapes.
fn names(given: impl Iterator<Item = String>) -> Result<Vec<String>, Refusal> {
    let mut taken = HashSet::from([SHAPE.to_owned()]);
    let mut names = Vec::new();
    for (number, name) in given.enumerate() {
        if number >= MOST_COLUMNS - 1 {
            return Err(refuse("This file has too many columns"));
        }
        // GDAL 3.8 drops the columns after a name with a line break.
        let name = name.replace(['\r', '\n'], " ");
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

/// Writes a table that GDAL reads, one row after another, or only measures it.
struct Writer {
    file: Option<::csv::Writer<File>>,
    bytes: u64,
    /// Whether the column after the shapes numbers the rows.
    numbered: bool,
}

impl Writer {
    /// A numbered table is for the shapes that are searched by area. It names its columns by their place, the number
    /// of the row first, as `geopackage::FEATURES_LAYER` does.
    fn create(path: Option<&str>, columns: &[(&str, &str)], numbered: bool) -> io::Result<Self> {
        let places: Vec<String> = (0..=columns.len()).map(|number| format!("c{number}")).collect();
        let columns: Vec<(&str, &str)> = if numbered {
            let kinds = ["Integer64"].into_iter().chain(columns.iter().map(|(_, kind)| *kind));
            places.iter().map(String::as_str).zip(kinds).collect()
        } else {
            columns.to_vec()
        };
        let file = match path {
            Some(path) => {
                let types: Vec<&str> = ["WKT"]
                    .into_iter()
                    .chain(columns.iter().map(|(_, kind)| *kind))
                    .collect();
                std::fs::write(format!("{path}t"), types.join(",") + "\n")?;
                Some(::csv::Writer::from_path(path).map_err(io::Error::other)?)
            }
            None => None,
        };
        let mut writer = Self {
            file,
            bytes: 0,
            numbered,
        };
        writer.row([SHAPE].into_iter().chain(columns.iter().map(|(name, _)| *name)))?;
        Ok(writer)
    }

    /// A row of the original, which is number `number`.
    fn numbered_row<'a>(
        &mut self,
        number: u64,
        shape: &'a str,
        values: impl IntoIterator<Item = &'a str>,
    ) -> io::Result<()> {
        let number = number.to_string();
        let number = self.numbered.then_some(number.as_str());
        let mut row: Vec<&str> = [shape].into_iter().chain(number).collect();
        for value in values {
            row.push(value);
        }
        self.row(row)
    }

    fn row<'a>(&mut self, values: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
        let bytes = &mut self.bytes;
        let values = values.into_iter().inspect(|value| *bytes += value.len() as u64 + 1);
        match &mut self.file {
            // The text of the error tells the runner whether the disk was full.
            Some(file) => file
                .write_record(values)
                .map_err(|error| io::Error::other(error.to_string())),
            None => {
                values.for_each(drop);
                Ok(())
            }
        }
    }

    /// Counts the text of a row that is not written.
    fn left_out<'a>(&mut self, values: impl IntoIterator<Item = &'a str>) {
        self.bytes += values.into_iter().map(|value| value.len() as u64 + 1).sum::<u64>();
    }

    fn finish(mut self) -> io::Result<u64> {
        if let Some(file) = &mut self.file {
            file.flush()?;
        }
        Ok(self.bytes)
    }
}
