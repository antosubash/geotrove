//! What reads hostile files with our own code. It runs inside the sandbox, as a second process of
//! this program, so that a crash or a trick reaches no further than it would in GDAL.

mod csv;
mod parquet;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::formats::Format;
use crate::job::{Failure, Tools};

/// Where the sandbox sees this program.
pub const PROGRAM: &str = "/geotrove-convert";

const COMMAND: &str = "read";
pub const SHAPEFILES: &str = "shapefiles";
pub const CSV_SIZE: &str = "csv-size";
pub const PARQUET_SIZE: &str = "parquet-size";
pub const CSV: &str = "csv";
pub const PARQUET: &str = "parquet";

/// The table of a CSV or GeoParquet file, in `work/`. A `.csvt` file beside it names the types.
pub const TABLE: &str = "read.csv";
/// The column of the table that holds the shapes.
const SHAPE: &str = "geom_wkt";
/// GDAL reads no more columns than this from a table.
const MOST_COLUMNS: usize = 2000;
/// A damaged file can ask for any amount of memory, which must not be taken from other jobs.
const MOST_MEMORY: u64 = 2 << 30;
const OUT_OF_MEMORY: &str = "This file needs more memory to read than the converter has";
const UNKNOWN_ENCODING: &str = "This file has text in an unknown encoding. Add a .cpg file that names it";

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
        if finished.errors.contains("memory allocation") {
            return Err(Failure::refused(OUT_OF_MEMORY));
        }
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
    // A lower limit that is already set stays.
    let already = getrlimit(Resource::As);
    let most = |limit: Option<u64>| Some(limit.map_or(MOST_MEMORY, |limit| limit.min(MOST_MEMORY)));
    let limit = Rlimit {
        current: most(already.current),
        maximum: most(already.maximum),
    };
    setrlimit(Resource::As, limit)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [SHAPEFILES, source] => answer(shapefiles(source)),
        [CSV_SIZE, source] => answer(csv::measure(source)),
        [PARQUET_SIZE, source] => answer(parquet::measure(source)),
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
    let mut parts = HashMap::new();
    let mut utf8_names = false;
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
        let ending = ending.to_ascii_lowercase();
        if ["shp", "shx", "dbf", "cpg"].contains(&ending.as_str()) {
            parts.insert((stem.to_owned(), ending.clone()), (number, entry.size()));
        }
        if ending == "shp" {
            utf8_names |= !name.is_ascii() && name.as_bytes() == entry.name_raw();
            shapefiles.push(name.to_string());
        }
    }
    shapefiles.sort_unstable();
    let mut bytes = 0_u64;
    for name in &shapefiles {
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        let part = |ending: &str| parts.get(&(stem.to_owned(), ending.to_owned()));
        for (_, size) in ["shp", "shx", "dbf"].into_iter().filter_map(part) {
            bytes = bytes.saturating_add(*size);
        }
        if let Some(&(number, _)) = part("dbf") {
            let named = match part("cpg") {
                Some(&(cpg, _)) => {
                    let mut text = String::new();
                    let entry = archive.by_index(cpg).map_err(|_| damaged())?;
                    // Whatever is not text names no encoding.
                    _ = entry.take(64).read_to_string(&mut text);
                    Some(is_known_encoding(&text))
                }
                None => None,
            };
            if named == Some(true) {
                continue;
            }
            let entry = archive.by_index(number).map_err(|_| damaged())?;
            // A `.cpg` that GDAL does not know takes the place of what the `.dbf` itself says.
            if !is_readable(entry, named.is_none()).map_err(|_| damaged())? {
                return Err(refuse(UNKNOWN_ENCODING));
            }
        }
    }
    Ok(Archive {
        shapefiles,
        bytes,
        utf8_names,
    })
}

/// Whether a `.cpg` file names an encoding that GDAL turns into UTF-8. UTF-8 itself is left to
/// be checked, because GDAL takes its word for it.
fn is_known_encoding(cpg: &str) -> bool {
    let name = cpg.trim().to_ascii_uppercase();
    let page = |number: &str| matches!(number.parse(), Ok(437 | 850 | 852 | 866 | 1250..=1258));
    let part = |number: &str| matches!(number.parse(), Ok(1..=16));
    name == "LATIN1"
        || page(&name)
        || ["CP", "WINDOWS-"]
            .iter()
            .any(|prefix| name.strip_prefix(prefix).is_some_and(page))
        || ["8859-", "ISO-8859-"]
            .iter()
            .any(|prefix| name.strip_prefix(prefix).is_some_and(part))
}

/// Whether GDAL reads the text of a `.dbf` file right: it names its encoding, or it is UTF-8.
/// Without that, GDAL keeps the bytes as they are.
fn is_readable(dbf: impl Read, byte_counts: bool) -> io::Result<bool> {
    let mut dbf = BufReader::new(dbf);
    let mut header = [0; 32];
    dbf.read_exact(&mut header)?;
    // Byte 29 names the encoding, and bytes 8 and 9 say where the rows begin.
    if byte_counts && header[29] != 0 {
        return Ok(true);
    }
    let start = u64::from(u16::from_le_bytes([header[8], header[9]]));
    io::copy(&mut dbf.by_ref().take(start.saturating_sub(32)), &mut io::sink())?;
    // The first bytes of a character whose rest is still to come.
    let mut left = Vec::new();
    loop {
        let read = dbf.fill_buf()?;
        if read.is_empty() {
            return Ok(left.is_empty());
        }
        let length = read.len();
        left.extend_from_slice(read);
        dbf.consume(length);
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
}

impl Writer {
    fn create(path: Option<&str>, columns: &[(&str, &str)]) -> io::Result<Self> {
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
        let mut writer = Self { file, bytes: 0 };
        writer.row([SHAPE].into_iter().chain(columns.iter().map(|(name, _)| *name)))?;
        Ok(writer)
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

    fn finish(mut self) -> io::Result<u64> {
        if let Some(file) = &mut self.file {
            file.flush()?;
        }
        Ok(self.bytes)
    }
}
