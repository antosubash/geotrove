//! CSV with a column of longitudes and one of latitudes.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::rc::Rc;

use csv::{ByteRecord, ReaderBuilder};

use super::geoparquet::{self, Datum, Rows};
use super::{Measure, NO_COORDINATES, Refusal, Table, Writer, coordinates, degrees, names, refuse, wkb};

const DAMAGED: &str = "This file is damaged or is not a CSV file";
const NOT_UTF8: &str = "This file is not valid text (UTF-8). Save it as UTF-8 and upload it again";
/// A longer row is a quote that never closes, which would pull the whole file into memory.
const LONGEST_ROW: usize = 16 * 1024 * 1024;
const BOM: &str = "\u{feff}";

/// What all values of a column so far allow it to be.
#[derive(Clone, Copy)]
struct Kind {
    is_empty: bool,
    is_integer: bool,
    is_number: bool,
}

impl Kind {
    const UNKNOWN: Self = Self {
        is_empty: true,
        is_integer: true,
        is_number: true,
    };

    fn add(&mut self, value: &str, comma: bool) {
        if value.is_empty() {
            return;
        }
        let value = decimal(value, comma);
        let digits = value.strip_prefix('-').unwrap_or(&value);
        // Codes such as `007` and `+43` are no numbers, because they would lose what they say.
        let is_integer =
            value.parse::<i64>().is_ok() && !value.starts_with('+') && (digits == "0" || !digits.starts_with('0'));
        // `01.11` and `12e4` are codes too. A sign marks a measurement, also with zeros before it.
        let is_padded = value.len() > 1 && value.starts_with('0') && value.as_bytes()[1].is_ascii_digit();
        // Programs write `1e-05` and `2E+02` on their own, and codes have no signed exponent.
        let is_written_as_number = value.contains('.') || ["e-", "e+", "E-", "E+"].iter().any(|e| value.contains(e));
        let is_fraction = is_written_as_number && !is_padded && number(&value).is_some();
        self.is_empty = false;
        self.is_integer &= is_integer;
        self.is_number &= (is_integer || is_fraction) && survives(&value);
    }

    fn name(self) -> &'static str {
        match self {
            Self { is_empty: true, .. } => "String",
            Self { is_integer: true, .. } => "Integer64",
            Self { is_number: true, .. } => "Real",
            _ => "String",
        }
    }
}

/// The value with a dot for its decimal comma, where semicolons separate the columns.
fn decimal(value: &str, comma: bool) -> String {
    let value = value.trim();
    match value.split_once(',') {
        Some((whole, part)) if comma && number(&format!("{whole}.{part}")).is_some() => format!("{whole}.{part}"),
        _ => value.to_owned(),
    }
}

/// Whether a 64-bit float holds the number with all its digits, so that it is written back with
/// the same value.
fn survives(value: &str) -> bool {
    /// The digits without the zeros around them, and the power of ten of the last one.
    fn digits(value: &str) -> Option<(String, i64)> {
        let value = value.trim_start_matches(['+', '-']);
        let (value, power) = value.split_once(['e', 'E']).unwrap_or((value, "0"));
        let (whole, part) = value.split_once('.').unwrap_or((value, ""));
        let all = format!("{whole}{part}");
        let kept = all.trim_end_matches('0');
        // The file names the exponent, so it can be at either end of its range.
        let power = power
            .parse::<i64>()
            .ok()?
            .checked_sub(i64::try_from(part.len()).ok()?)?;
        let power = power.checked_add(i64::try_from(all.len() - kept.len()).ok()?)?;
        let kept = kept.trim_start_matches('0');
        Some((kept.to_owned(), if kept.is_empty() { 0 } else { power }))
    }
    let (Some(number), Some(given)) = (number(value), digits(value)) else {
        return false;
    };
    // No float says more than 17 digits. Programs often write all of them, such as
    // `48.858370000000001`, so the float is written with as many digits as the value has. Others
    // write the fewest that lead back to the float, which can differ in the last one.
    let count = given.0.len().max(1);
    let written = |text: String| digits(&text).as_ref() == Some(&given);
    count <= 17 && (written(format!("{number:.*e}", count - 1)) || written(format!("{number:e}")))
}

fn number(value: &str) -> Option<f64> {
    value.parse().ok().filter(|number: &f64| number.is_finite())
}

/// Stops reading once a row takes more than is allowed for one.
struct Limited<R> {
    inner: R,
    left: Rc<Cell<usize>>,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.left.get() == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let read = self.inner.read(buffer)?;
        self.left.set(self.left.get().saturating_sub(read));
        Ok(read)
    }
}

/// The separator that a first line such as `sep=;` names, which Excel writes.
fn named_delimiter(line: &[u8]) -> Option<u8> {
    let line = line.strip_prefix(BOM.as_bytes()).unwrap_or(line);
    match line.strip_prefix(b"sep=")?.trim_ascii_end() {
        [separator @ (b',' | b';' | b'|')] => Some(*separator),
        // The tab itself is trimmed away.
        [] => Some(b'\t'),
        _ => None,
    }
}

/// Opens the file where its table begins.
fn open(source: &str) -> io::Result<File> {
    let mut file = File::open(source)?;
    let mut line = Vec::new();
    BufReader::new((&mut file).take(64)).read_until(b'\n', &mut line)?;
    let start = named_delimiter(&line).map_or(0, |_| line.len() as u64);
    file.seek(SeekFrom::Start(start))?;
    Ok(file)
}

/// The one of comma, semicolon and tab under which the first line names both coordinate columns,
/// and of those the one it has most of. Names may hold the other two.
fn delimiter(source: &str) -> Result<u8, Refusal> {
    let mut line = Vec::new();
    BufReader::new(File::open(source)?.take(64 * 1024)).read_until(b'\n', &mut line)?;
    if let Some(separator) = named_delimiter(&line) {
        return Ok(separator);
    }
    let text = String::from_utf8_lossy(&line);
    let count = |separator: u8| {
        let mut quoted = false;
        line.iter()
            .filter(|&&byte| {
                quoted ^= byte == b'"';
                !quoted && byte == separator
            })
            .count()
    };
    let places = |separator: u8| {
        let names: Vec<String> = text
            .trim_start_matches(BOM)
            .split(char::from(separator))
            .map(|name| name.trim().trim_matches('"').to_owned())
            .collect();
        coordinates(&names).is_some()
    };
    // The last of equals wins, so the comma comes last.
    let found = (*b"\t;,").into_iter().max_by_key(|&s| (places(s), count(s)));
    Ok(found.filter(|&s| count(s) > 0).unwrap_or(b','))
}

/// Calls `each` with every row, the first one too, as text.
fn rows(source: &str, delimiter: u8, mut each: impl FnMut(u64, &[&str]) -> Result<(), Refusal>) -> Result<(), Refusal> {
    let left = Rc::new(Cell::new(LONGEST_ROW));
    let file = Limited {
        inner: open(source)?,
        left: Rc::clone(&left),
    };
    let mut reader = ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .from_reader(file);
    let mut record = ByteRecord::new();
    let mut row = 0;
    // An error here is a row of the wrong length, or one without end.
    while reader.read_byte_record(&mut record).map_err(|_| refuse(DAMAGED))? {
        left.set(LONGEST_ROW);
        if record.as_slice().contains(&0) {
            return Err(refuse(DAMAGED));
        }
        let fields: Vec<&str> = record
            .iter()
            .map(std::str::from_utf8)
            .collect::<Result<_, _>>()
            .map_err(|_| refuse(NOT_UTF8))?;
        each(row, &fields)?;
        row += 1;
    }
    Ok(())
}

/// The names of the columns, for an owner to choose from.
pub fn columns(source: &str) -> Result<Vec<String>, Refusal> {
    let mut header = Vec::new();
    let read = rows(source, delimiter(source)?, |row, fields| {
        if row > 0 {
            // Only the first row is wanted, and the file may be large.
            return Err(refuse(""));
        }
        header = names(fields.iter().map(|name| name.trim_start_matches(BOM).trim().to_owned()))?;
        Ok(())
    });
    if header.is_empty() {
        read?;
    }
    Ok(header)
}

/// Counts the rows and columns, and the rows with a place, before there is room for the table.
pub fn measure(source: &str) -> Result<Measure, Refusal> {
    let (mut all, mut columns, mut names) = (0_u64, 0, 0);
    let delimiter = delimiter(source)?;
    let (mut place, mut placed) = (None, 0);
    rows(source, delimiter, |row, fields| {
        all += 1;
        columns = fields.len() as u64;
        if row == 0 {
            names = fields.iter().map(|name| name.len() as u64).sum();
            let header: Vec<String> = fields
                .iter()
                .map(|name| name.trim_start_matches(BOM).trim().to_owned())
                .collect();
            place = coordinates(&header);
        } else if let Some(place) = place {
            placed += u64::from(place_in(fields, place, delimiter == b';').is_some());
        }
        Ok(())
    })?;
    Ok(Measure {
        rows: all.saturating_sub(1),
        columns,
        names,
        bytes: std::fs::metadata(source)?.len(),
        placed: place.map(|_| placed),
    })
}

/// The longitude and latitude of a row in these columns, if it has usable ones.
fn place_in(fields: &[&str], (longitude, latitude): (usize, usize), comma: bool) -> Option<(f64, f64)> {
    let value = |column: usize| number(&decimal(fields.get(column)?, comma));
    degrees(value(longitude), value(latitude))
}

/// What the first pass over a file finds out about it.
struct Survey {
    delimiter: u8,
    header: Vec<String>,
    kinds: Vec<&'static str>,
    /// The columns of the longitude and of the latitude, if the file has them.
    place: Option<(usize, usize)>,
    rows: i64,
    /// Rows without usable coordinates.
    skipped: i64,
}

impl Survey {
    fn of(source: &str) -> Result<Self, Refusal> {
        let delimiter = delimiter(source)?;
        let comma = delimiter == b';';
        let mut survey = Self {
            delimiter,
            header: Vec::new(),
            kinds: Vec::new(),
            place: None,
            rows: 0,
            skipped: 0,
        };
        let mut kinds = Vec::new();
        rows(source, delimiter, |row, fields| {
            if row == 0 {
                survey.header = names(fields.iter().map(|name| name.trim_start_matches(BOM).trim().to_owned()))?;
                kinds = vec![Kind::UNKNOWN; survey.header.len()];
                survey.place = coordinates(&survey.header);
                return Ok(());
            }
            survey.rows += 1;
            survey.skipped += i64::from(survey.place_of(fields).is_none());
            for (kind, value) in kinds.iter_mut().zip(fields) {
                kind.add(value, comma);
            }
            Ok(())
        })?;
        if survey.header.is_empty() {
            return Err(refuse(DAMAGED));
        }
        survey.kinds = kinds.into_iter().map(Kind::name).collect();
        Ok(survey)
    }

    fn comma(&self) -> bool {
        self.delimiter == b';'
    }

    /// The columns of places, which a map cannot do without.
    fn places(&self) -> Result<(usize, usize), Refusal> {
        self.place.ok_or_else(|| refuse(NO_COORDINATES))
    }

    /// The longitude and latitude of a row, if it has usable ones.
    fn place_of(&self, fields: &[&str]) -> Option<(f64, f64)> {
        place_in(fields, self.place?, self.comma())
    }

    fn columns(&self) -> Vec<(&str, &str)> {
        self.header
            .iter()
            .map(String::as_str)
            .zip(self.kinds.iter().copied())
            .collect()
    }
}

pub fn read(source: &str, table: &str, numbered: bool) -> Result<Table, Refusal> {
    let survey = Survey::of(source)?;
    let place = survey.places()?;
    let columns = survey.columns();
    let mut writer = Writer::create(Some(table), &columns, numbered)?;
    rows(source, survey.delimiter, |row, fields| {
        let Some((x, y)) = survey.place_of(fields).filter(|_| row > 0) else {
            return Ok(());
        };
        let shape = format!("POINT ({x} {y})");
        let values: Vec<String> = fields
            .iter()
            .zip(&columns)
            .map(|(value, (_, kind))| match *kind {
                "String" => (*value).to_owned(),
                _ => decimal(value, survey.comma()),
            })
            .collect();
        writer.numbered_row(row, &shape, values.iter().map(String::as_str))?;
        Ok(())
    })?;
    writer.finish()?;
    Ok(Table {
        columns: columns
            .iter()
            .map(|&(name, kind)| (name.to_owned(), kind.to_owned()))
            .collect(),
        rows: survey.rows,
        skipped: Some(survey.skipped),
        coordinates: Some([survey.header[place.0].clone(), survey.header[place.1].clone()]),
        shape: "Point".to_owned(),
        crs: "EPSG:4326".to_owned(),
        system: "EPSG:4326".to_owned(),
    })
}

/// Writes every row as GeoParquet, also those without usable coordinates, which have no shape.
pub fn table(source: &str, table: &str) -> Result<(), Refusal> {
    let survey = Survey::of(source)?;
    survey.places()?;
    write(source, table, &survey, Some("geometry"))
}

/// Writes every row of a file as a table without places.
pub fn plain(source: &str, table: &str) -> Result<Table, Refusal> {
    let survey = Survey::of(source)?;
    write(source, table, &survey, None)?;
    Ok(Table {
        columns: survey
            .columns()
            .into_iter()
            .map(|(name, kind)| (name.to_owned(), kind.to_owned()))
            .collect(),
        rows: survey.rows,
        skipped: None,
        coordinates: None,
        shape: String::new(),
        crs: String::new(),
        system: String::new(),
    })
}

fn write(source: &str, table: &str, survey: &Survey, shape: Option<&str>) -> Result<(), Refusal> {
    let columns: Vec<(&str, geoparquet::Kind)> = survey
        .columns()
        .into_iter()
        .map(|(name, kind)| (name, geoparquet::Kind::of(kind, None)))
        .collect();
    let mut output = Rows::create(table, &columns, shape, None)?;
    rows(source, survey.delimiter, |row, fields| {
        if row == 0 {
            return Ok(());
        }
        let shape = survey.place_of(fields).map(wkb);
        let cells = fields.iter().zip(&columns).map(|(value, (_, kind))| {
            let number = || decimal(value, survey.comma());
            match kind {
                geoparquet::Kind::Int64 => number().parse().map_or(Datum::Null, Datum::Integer),
                geoparquet::Kind::Float64 => number().parse().map_or(Datum::Null, Datum::Real),
                _ => Datum::Text(value),
            }
        });
        // Every value fits, because the kinds come from the same values.
        output.add(cells, shape.as_deref())?;
        Ok(())
    })?;
    output.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::survives;

    #[test]
    fn the_shortest_way_to_write_a_float_is_a_number_too() {
        // With as many digits, the float would be written with a last 2 instead of the 3.
        assert!(survives("1.6582067800885623e15"));
        assert!(survives("48.858370000000001"));
        assert!(!survives("9007199254740993"));
        assert!(!survives("0.12345678901234567890"));
    }

    #[test]
    fn an_exponent_at_the_end_of_its_range_stops_nothing() {
        assert!(!survives("0.0e+9223372036854775807"));
        assert!(!survives("10e9223372036854775807"));
        assert!(!survives("0.5e-9223372036854775808"));
    }
}
