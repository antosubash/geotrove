//! The sheets of an Excel or OpenDocument spreadsheet, each as a table. The first row with a value names the
//! columns, and the values of the cells say their types, so a code that is typed as text stays one.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;

use arrow_array::timezone::Tz;
use arrow_cast::parse::string_to_datetime;
use calamine::{Data, DataRef, ExcelDateTime, Ods, OdsError, Reader, SheetType, SheetVisible, Xlsx, XlsxError};
use serde::{Deserialize, Serialize};

use super::geoparquet::{self, Datum, Rows};
use super::{MOST_COLUMNS, Refusal, names, refuse};

/// More sheets than anyone can look through.
const MOST_SHEETS: usize = 100;
/// Excel allows 31 characters, but a hand-made file can name a sheet with any number.
const LONGEST_NAME: usize = 100;
const TOO_WIDE: &str = "This file has too many columns";
const NO_DATA: &str = "This spreadsheet has no data";
const PROTECTED: &str = "This file is protected with a password. Save it without one and upload it again";

/// What the tables of a spreadsheet take, before they are written.
#[derive(Default, Serialize, Deserialize)]
pub struct Size {
    pub rows: u64,
    /// Of all rows together, the values that each has a place for.
    pub cells: u64,
    /// The length of all values as text, and of all names.
    pub bytes: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    pub rows: i64,
    /// Name and type, as GDAL names it.
    pub columns: Vec<(String, String)>,
}

#[derive(Clone, PartialEq)]
enum Value {
    Number(f64),
    Boolean(bool),
    /// As `2024-05-31`.
    Date(String),
    /// As `2024-05-31T10:00:00`, without a time zone, which a spreadsheet does not have.
    DateTime(String),
    Text(String),
}

impl Value {
    fn text(&self) -> String {
        match self {
            // Whole numbers without the `.0` that the float has.
            Self::Number(number) if is_whole(*number) => format!("{number:.0}"),
            Self::Number(number) => number.to_string(),
            Self::Boolean(value) => value.to_string(),
            Self::Date(text) | Self::DateTime(text) | Self::Text(text) => text.clone(),
        }
    }
}

/// Whether a float holds a whole number with all its digits.
fn is_whole(number: f64) -> bool {
    number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_992.0
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Boolean,
    Integer,
    Real,
    Date,
    DateTime,
    Text,
}

impl Kind {
    fn of(value: &Value) -> Self {
        match value {
            Value::Number(number) if is_whole(*number) => Self::Integer,
            Value::Number(_) => Self::Real,
            Value::Boolean(_) => Self::Boolean,
            Value::Date(_) => Self::Date,
            Value::DateTime(_) => Self::DateTime,
            Value::Text(_) => Self::Text,
        }
    }

    /// What a column is that holds both.
    fn with(self, other: Self) -> Self {
        match (self, other) {
            _ if self == other => self,
            (Self::Integer, Self::Real) | (Self::Real, Self::Integer) => Self::Real,
            (Self::Date, Self::DateTime) | (Self::DateTime, Self::Date) => Self::DateTime,
            _ => Self::Text,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Boolean => "Boolean",
            Self::Integer => "Integer64",
            Self::Real => "Real",
            Self::Date => "Date",
            Self::DateTime => "DateTime",
            Self::Text => "String",
        }
    }

    fn stored(self) -> geoparquet::Kind {
        match self {
            Self::Boolean => geoparquet::Kind::Boolean,
            Self::Integer => geoparquet::Kind::Int64,
            Self::Real => geoparquet::Kind::Float64,
            Self::Date => geoparquet::Kind::Date,
            Self::DateTime => geoparquet::Kind::DateTime { zoned: false },
            Self::Text => geoparquet::Kind::Text,
        }
    }
}

/// The values of one row, by their column.
type Row = BTreeMap<u32, Value>;

enum Book {
    Excel(Box<Xlsx<BufReader<File>>>),
    Open(Box<Ods<BufReader<File>>>),
}

impl Book {
    fn open(source: &str) -> Result<Self, Refusal> {
        let file = BufReader::new(File::open(source)?);
        if source.ends_with(".ods") {
            let damaged = |error| match error {
                OdsError::Password => refuse(PROTECTED),
                _ => refuse("This file is damaged, too large or not an OpenDocument spreadsheet"),
            };
            Ok(Self::Open(Box::new(Ods::new(file).map_err(damaged)?)))
        } else {
            let damaged = |error| match error {
                XlsxError::Password => refuse(PROTECTED),
                _ => damaged_excel(),
            };
            Ok(Self::Excel(Box::new(Xlsx::new(file).map_err(damaged)?)))
        }
    }

    /// The worksheets that are not hidden.
    fn sheets(&self) -> Vec<String> {
        let all = match self {
            Self::Excel(book) => book.sheets_metadata(),
            Self::Open(book) => book.sheets_metadata(),
        };
        all.iter()
            .filter(|sheet| sheet.typ == SheetType::WorkSheet && sheet.visible == SheetVisible::Visible)
            .map(|sheet| sheet.name.clone())
            .collect()
    }

    /// Calls `each` with every row of a sheet that has a value, from the top.
    fn rows(&mut self, sheet: &str, mut each: impl FnMut(&Row) -> Result<(), Refusal>) -> Result<(), Refusal> {
        let mut row = Row::new();
        match self {
            // Read one cell after the other, so that a large sheet is never held whole.
            Self::Excel(book) => {
                let mut cells = book.worksheet_cells_reader(sheet).map_err(|_| damaged_excel())?;
                let mut number = 0;
                while let Some(cell) = cells.next_cell().map_err(|_| damaged_excel())? {
                    let (at, column) = cell.get_position();
                    let Some(value) = value(cell.get_value()) else {
                        continue;
                    };
                    if at != number && !row.is_empty() {
                        // A row that comes back would make two rows of one.
                        if at < number {
                            return Err(damaged_excel());
                        }
                        each(&row)?;
                        row.clear();
                    }
                    number = at;
                    row.insert(column, value);
                    if row.len() >= MOST_COLUMNS {
                        return Err(refuse(TOO_WIDE));
                    }
                }
                if !row.is_empty() {
                    each(&row)?;
                }
            }
            Self::Open(book) => {
                let range = book
                    .worksheet_range(sheet)
                    .map_err(|_| refuse("This file is damaged, too large or not an OpenDocument spreadsheet"))?;
                let Some((_, first)) = range.start() else {
                    return Ok(());
                };
                for cells in range.rows() {
                    row.clear();
                    for (column, cell) in (first..).zip(cells) {
                        if let Some(value) = value(&borrowed(cell)) {
                            row.insert(column, value);
                        }
                        if row.len() >= MOST_COLUMNS {
                            return Err(refuse(TOO_WIDE));
                        }
                    }
                    if !row.is_empty() {
                        each(&row)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn damaged_excel() -> Refusal {
    refuse("This file is damaged or is not an Excel spreadsheet")
}

/// A cell of an OpenDocument sheet, as one of an Excel sheet comes.
fn borrowed(cell: &Data) -> DataRef<'_> {
    match cell {
        Data::Int(number) => DataRef::Int(*number),
        Data::Float(number) => DataRef::Float(*number),
        Data::String(text) => DataRef::SharedString(text),
        Data::Bool(value) => DataRef::Bool(*value),
        Data::DateTime(time) => DataRef::DateTime(*time),
        Data::DateTimeIso(text) => DataRef::DateTimeIso(text.clone()),
        Data::DurationIso(text) => DataRef::DurationIso(text.clone()),
        Data::Error(error) => DataRef::Error(error.clone()),
        Data::Empty => DataRef::Empty,
    }
}

/// What a cell holds, or nothing if it is empty or shows an error.
fn value(cell: &DataRef) -> Option<Value> {
    let text = |text: &str| {
        let text = text.replace('\0', "");
        (!text.trim().is_empty()).then_some(Value::Text(text))
    };
    match cell {
        DataRef::Int(number) => number.to_string().parse().ok().map(Value::Number),
        DataRef::Float(number) => number.is_finite().then_some(Value::Number(*number)),
        DataRef::String(value) => text(value),
        DataRef::SharedString(value) => text(value),
        DataRef::Bool(value) => Some(Value::Boolean(*value)),
        DataRef::DateTime(time) => Some(moment(*time)),
        DataRef::DateTimeIso(value) => Some(iso(value)),
        DataRef::DurationIso(value) => text(&duration(value)),
        DataRef::Error(_) | DataRef::Empty => None,
    }
}

/// A number that Excel shows as a date or a time.
fn moment(time: ExcelDateTime) -> Value {
    let days = time.as_f64();
    if time.is_duration() || (0.0..1.0).contains(&days) {
        // A time of day, or how long something took.
        let seconds = (days * 86400.0).round();
        return Value::Text(clock(seconds));
    }
    let (year, month, day, hour, minute, second, millis) = time.to_ymd_hms_milli();
    if !(0.0..3_000_000.0).contains(&days) || year > 9999 {
        return Value::Number(days);
    }
    let date = format!("{year:04}-{month:02}-{day:02}");
    if (hour, minute, second, millis) == (0, 0, 0, 0) {
        return Value::Date(date);
    }
    let fraction = if millis == 0 {
        String::new()
    } else {
        format!(".{millis:03}")
    };
    Value::DateTime(format!("{date}T{hour:02}:{minute:02}:{second:02}{fraction}"))
}

fn clock(seconds: f64) -> String {
    let sign = if seconds < 0.0 { "-" } else { "" };
    let seconds = seconds.abs();
    let (hours, minutes, seconds) = (
        (seconds / 3600.0).floor(),
        (seconds / 60.0).floor() % 60.0,
        seconds % 60.0,
    );
    format!("{sign}{hours:02.0}:{minutes:02.0}:{seconds:02.0}")
}

/// A date or time as OpenDocument writes it. One that cannot be read stays text.
fn iso(text: &str) -> Value {
    if text.len() == 10 && geoparquet::date(text).is_some() {
        return Value::Date(text.to_owned());
    }
    let utc: Result<Tz, _> = "+00:00".parse();
    let is_time = utc.is_ok_and(|utc| string_to_datetime(&utc, text).is_ok());
    // A time that names a zone would be moved, so it stays as it is written.
    let is_zoned = text.ends_with('Z') || text.get(10..).is_some_and(|time| time.contains(['+', '-']));
    match is_time && !is_zoned {
        true => Value::DateTime(text.to_owned()),
        false => Value::Text(text.to_owned()),
    }
}

/// `PT12H30M00S`, which is how OpenDocument writes a time, as `12:30:00`.
fn duration(text: &str) -> String {
    let parts = || {
        let rest = text.strip_prefix("PT")?;
        let (hours, rest) = rest.split_once('H')?;
        let (minutes, rest) = rest.split_once('M')?;
        let seconds = rest.strip_suffix('S')?;
        let number = |part: &str| part.parse::<f64>().ok().filter(|number| number.is_finite());
        Some(number(hours)? * 3600.0 + number(minutes)? * 60.0 + number(seconds)?)
    };
    parts().map_or_else(|| text.to_owned(), |seconds| clock(seconds.round()))
}

/// Rows that are looked at for the names of the columns. A title and notes rarely take more.
const MOST_TITLE_ROWS: usize = 20;

/// How many rows of one value each stand above the first row of several, which then names the columns.
fn title_rows(book: &mut Book, sheet: &str) -> Result<usize, Refusal> {
    let (mut seen, mut titles, mut is_done) = (0, 0, false);
    let read = book.rows(sheet, |row| {
        if row.len() > 1 {
            titles = seen;
        }
        seen += 1;
        is_done = row.len() > 1 || seen == MOST_TITLE_ROWS;
        // Only the top is wanted, and the sheet may be large.
        match is_done {
            true => Err(refuse("")),
            false => Ok(()),
        }
    });
    if !is_done {
        read?;
    }
    Ok(titles)
}

/// What a first pass over a sheet finds.
struct Survey {
    name: String,
    /// The names of the columns, the number of the first one, and what each holds.
    header: Vec<String>,
    /// Rows above the one of the names.
    titles: usize,
    first: u32,
    kinds: Vec<Kind>,
    rows: u64,
    bytes: u64,
}

impl Survey {
    /// `None` for a sheet without a value.
    fn of(book: &mut Book, sheet: &str) -> Result<Option<Self>, Refusal> {
        let mut header: Option<Row> = None;
        let mut kinds: BTreeMap<u32, Option<Kind>> = BTreeMap::new();
        let (mut rows, mut bytes) = (0_u64, 0_u64);
        let titles = title_rows(book, sheet)?;
        let mut above = titles;
        book.rows(sheet, |row| {
            if above > 0 {
                above -= 1;
                return Ok(());
            }
            let is_header = header.is_none();
            for (column, value) in row {
                let kind = kinds.entry(*column).or_default();
                if !is_header {
                    let new = Kind::of(value);
                    *kind = Some(kind.map_or(new, |kind| kind.with(new)));
                }
                bytes += value.text().len() as u64 + 1;
            }
            if kinds.len() >= MOST_COLUMNS {
                return Err(refuse(TOO_WIDE));
            }
            if is_header {
                header = Some(row.clone());
            } else {
                rows += 1;
            }
            Ok(())
        })?;
        let (Some(header), Some((&first, _)), Some((&last, _))) =
            (header, kinds.first_key_value(), kinds.last_key_value())
        else {
            return Ok(None);
        };
        if (last - first) as usize >= MOST_COLUMNS - 1 {
            return Err(refuse(TOO_WIDE));
        }
        let header = names((first..=last).map(|column| header.get(&column).map(Value::text).unwrap_or_default()))?;
        bytes += header.iter().map(|name| name.len() as u64).sum::<u64>();
        let kinds = (first..=last)
            .map(|column| kinds.get(&column).copied().flatten().unwrap_or(Kind::Text))
            .collect();
        Ok(Some(Self {
            name: sheet.to_owned(),
            header,
            titles,
            first,
            kinds,
            rows,
            bytes,
        }))
    }
}

fn surveys(book: &mut Book) -> Result<Vec<Survey>, Refusal> {
    let mut found = Vec::new();
    for sheet in book.sheets() {
        let Some(survey) = Survey::of(book, &sheet)? else {
            continue;
        };
        if found.len() == MOST_SHEETS {
            return Err(refuse("This spreadsheet has more than 100 sheets with data"));
        }
        found.push(survey);
    }
    if found.is_empty() {
        return Err(refuse(NO_DATA));
    }
    Ok(found)
}

pub(super) fn measure(source: &str) -> Result<Size, Refusal> {
    let mut size = Size::default();
    for sheet in surveys(&mut Book::open(source)?)? {
        size.rows = size.rows.saturating_add(sheet.rows);
        size.cells = size
            .cells
            .saturating_add(sheet.rows.saturating_mul(sheet.header.len() as u64));
        size.bytes = size.bytes.saturating_add(sheet.bytes);
    }
    Ok(size)
}

/// Writes the table of each sheet to the file that `output` names by its number.
pub(super) fn tables(source: &str, output: impl Fn(usize) -> String) -> Result<Vec<Sheet>, Refusal> {
    let mut book = Book::open(source)?;
    let surveys = surveys(&mut book)?;
    let shown = names(
        surveys
            .iter()
            .map(|sheet| sheet.name.chars().take(LONGEST_NAME).collect()),
    )?;
    let mut sheets = Vec::new();
    for (number, (survey, name)) in surveys.into_iter().zip(shown).enumerate() {
        let columns: Vec<(&str, geoparquet::Kind)> = survey
            .header
            .iter()
            .map(String::as_str)
            .zip(survey.kinds.iter().map(|kind| kind.stored()))
            .collect();
        let mut table = Rows::create(&output(number), &columns, None, None)?;
        let mut above = survey.titles + 1;
        book.rows(&survey.name, |row| {
            if above > 0 {
                above -= 1;
                return Ok(());
            }
            let texts: Vec<Option<String>> = (survey.first..)
                .zip(&survey.kinds)
                .map(|(column, kind)| match (row.get(&column), kind) {
                    (Some(value), Kind::Date | Kind::DateTime | Kind::Text) => Some(value.text()),
                    _ => None,
                })
                .collect();
            let cells = (survey.first..)
                .zip(&survey.kinds)
                .zip(&texts)
                .map(|((column, kind), text)| match (row.get(&column), kind, text) {
                    (_, _, Some(text)) => Datum::Text(text),
                    (Some(&Value::Number(number)), Kind::Integer, _) => Datum::Integer(number as i64),
                    (Some(&Value::Number(number)), Kind::Real, _) => Datum::Real(number),
                    (Some(&Value::Boolean(value)), Kind::Boolean, _) => Datum::Integer(value.into()),
                    _ => Datum::Null,
                });
            // Every value fits, because the kinds come from the same values.
            table.add(cells, None)?;
            Ok(())
        })?;
        table.finish()?;
        sheets.push(Sheet {
            name,
            rows: i64::try_from(survey.rows).unwrap_or(i64::MAX),
            columns: survey
                .header
                .into_iter()
                .zip(survey.kinds)
                .map(|(name, kind)| (name, kind.name().to_owned()))
                .collect(),
        });
    }
    Ok(sheets)
}
