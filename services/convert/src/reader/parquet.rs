//! GeoParquet, and Parquet with columns of coordinates, one batch of rows after another.

use std::fs::File;
use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::{Array, ArrayRef, BinaryArray, RecordBatch};
use arrow_cast::cast;
use arrow_cast::display::{ArrayFormatter, FormatOptions};
use arrow_schema::{DataType, Field};
use geozero::ToWkt;
use geozero::wkb::Wkb;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use serde_json::Value;

use super::geoparquet::{Output, free_name};
use super::{Measure, NO_COORDINATES, Refusal, Table, Writer, coordinates, degrees, names, refuse, wkb};

/// Few, because a batch is limited in rows and not in bytes, and one value may be large.
const ROWS_AT_ONCE: usize = 32;
/// A repeated value takes almost no room in the file, so its text is counted no further than this
/// many times the size of the file, or a gigabyte.
const MOST_EXPANSION: u64 = 100;
const TOO_LARGE: &str = "This file needs far more disk space than its size suggests";
const DAMAGED: &str = "This file is damaged or is not a Parquet file";
const NO_SYSTEM: &str = "This file has no coordinate system";
const ODD_SYSTEM: &str = "This file names its coordinate system in a way that is not supported";
const NOT_WKB: &str = "This GeoParquet file stores shapes in a way that is not supported. Save them as WKB";

fn damaged<E>(_: E) -> Refusal {
    refuse(DAMAGED)
}

fn open(source: &str) -> Result<ParquetRecordBatchReaderBuilder<File>, Refusal> {
    ParquetRecordBatchReaderBuilder::try_new(File::open(source)?).map_err(damaged)
}

/// How the values of one column go into the table.
struct Column {
    number: usize,
    name: String,
    /// As GDAL names it.
    kind: &'static str,
}

impl Column {
    fn kind(data: &DataType) -> &'static str {
        match data {
            DataType::Boolean => "Integer(Boolean)",
            DataType::Int8 | DataType::Int16 | DataType::Int32 | DataType::UInt8 | DataType::UInt16 => "Integer",
            DataType::Int64 | DataType::UInt32 => "Integer64",
            DataType::UInt64
            | DataType::Float16
            | DataType::Float32
            | DataType::Float64
            | DataType::Decimal32(..)
            | DataType::Decimal64(..)
            | DataType::Decimal128(..)
            | DataType::Decimal256(..) => "Real",
            DataType::Date32 | DataType::Date64 => "Date",
            DataType::Timestamp(..) => "DateTime",
            DataType::Binary | DataType::LargeBinary | DataType::BinaryView | DataType::FixedSizeBinary(_) => "Binary",
            DataType::Dictionary(_, values) => Self::kind(values),
            _ => "String",
        }
    }
}

/// The values of a column as text. Times are stored as UTC, and are marked as that.
fn texts(column: &ArrayRef, kind: &str) -> Result<Vec<String>, Refusal> {
    let mut column = column.clone();
    let mut zone = "";
    if let DataType::Dictionary(_, values) = column.data_type() {
        column = cast(&column, values).map_err(damaged)?;
    }
    if let DataType::Timestamp(unit, Some(_)) = column.data_type() {
        let unzoned = DataType::Timestamp(*unit, None);
        column = cast(&column, &unzoned).map_err(damaged)?;
        zone = "Z";
    }
    let settings = FormatOptions::default();
    let formatter = ArrayFormatter::try_new(column.as_ref(), &settings).map_err(damaged)?;
    (0..column.len())
        .map(|row| {
            if column.is_null(row) {
                return Ok(String::new());
            }
            // A time outside the calendar, such as one that stands for "never", is left empty.
            let Ok(text) = formatter.value(row).try_to_string() else {
                return Ok(String::new());
            };
            Ok(match kind {
                "Integer(Boolean)" => u8::from(text == "true").to_string(),
                // Tiles have no way to say that a number is not one.
                "Real" if !text.parse::<f64>().is_ok_and(f64::is_finite) => String::new(),
                "DateTime" => text + zone,
                _ => text,
            })
        })
        .collect()
}

/// What the `geo` entry of the file says about its shapes.
struct Geo {
    column: String,
    shape: String,
    crs: String,
    system: String,
    /// The `crs` entry itself, which is left out for longitude and latitude on WGS 84.
    definition: Option<Value>,
    /// What else the file says about its shapes that stays true in the table.
    about: Vec<(&'static str, Value)>,
    /// Boxes around the shapes, which help to search the file and mean nothing to a reader.
    covering: Vec<String>,
    /// The numbers of the columns of longitude and latitude, where the file has no shapes of its own.
    points: Option<(usize, usize)>,
}

/// The one kind that all shapes have, as far as the file says.
fn shape(types: &Value) -> String {
    let base = |kind: &Value| {
        let kind = kind.as_str()?.split(' ').next()?;
        Some(kind.trim_start_matches("Multi").to_owned())
    };
    let kinds: Option<Vec<String>> = types.as_array().map(|types| types.iter().filter_map(base).collect());
    match kinds.as_deref() {
        Some([first, rest @ ..]) if rest.iter().all(|kind| kind == first) => first.clone(),
        _ => "Geometry".to_owned(),
    }
}

fn geo(text: &str) -> Result<Geo, Refusal> {
    let about: Value = serde_json::from_str(text).map_err(damaged)?;
    let column = about["primary_column"].as_str().ok_or_else(|| refuse(DAMAGED))?;
    let shapes = about["columns"].get(column).ok_or_else(|| refuse(DAMAGED))?;
    if !shapes["encoding"]
        .as_str()
        .is_some_and(|encoding| encoding.eq_ignore_ascii_case("WKB"))
    {
        return Err(refuse(NOT_WKB));
    }
    let (crs, system) = match shapes.get("crs") {
        // Longitude and latitude on WGS 84, as the specification has it.
        None => ("EPSG:4326".to_owned(), "OGC:CRS84".to_owned()),
        Some(crs) => {
            let kind = crs["type"].as_str().unwrap_or_default();
            if crs.is_null() || kind == "EngineeringCRS" {
                return Err(refuse(NO_SYSTEM));
            }
            if !kind.ends_with("CRS") {
                return Err(refuse(ODD_SYSTEM));
            }
            let code = crs["id"]["authority"].as_str().zip(match &crs["id"]["code"] {
                Value::Number(code) => Some(code.to_string()),
                code => code.as_str().map(str::to_owned),
            });
            let name = code.map_or_else(|| crs.to_string(), |(authority, code)| format!("{authority}:{code}"));
            // It goes to `ogr2ogr` as one argument.
            let definition = crs.to_string();
            if definition.len() > 64 * 1024 {
                return Err(refuse(ODD_SYSTEM));
            }
            (name, definition)
        }
    };
    let covering = shapes["covering"].as_object().into_iter().flatten();
    let covering = covering
        .filter_map(|(_, sides)| sides["xmin"][0].as_str().map(str::to_owned))
        .collect();
    Ok(Geo {
        column: column.to_owned(),
        shape: shape(&shapes["geometry_types"]),
        crs,
        system,
        definition: shapes.get("crs").cloned(),
        about: ["edges", "epoch", "orientation"]
            .into_iter()
            .filter_map(|key| Some((key, shapes.get(key)?.clone())))
            .collect(),
        covering,
        points: None,
    })
}

/// The names of the columns, for an owner to choose from.
pub fn names_of(source: &str) -> Result<Vec<String>, Refusal> {
    let file = open(source)?;
    Ok(file
        .schema()
        .fields()
        .iter()
        .map(|field| field.name().clone())
        .collect())
}

/// A file that says nothing about shapes has points, if it has columns of coordinates.
fn points(file: &ParquetRecordBatchReaderBuilder<File>) -> Option<Geo> {
    let names: Vec<String> = file
        .schema()
        .fields()
        .iter()
        .map(|field| field.name().clone())
        .collect();
    let points = coordinates(&names)?;
    Some(Geo {
        column: "geometry".to_owned(),
        shape: "Point".to_owned(),
        crs: "EPSG:4326".to_owned(),
        system: "EPSG:4326".to_owned(),
        definition: None,
        about: Vec::new(),
        covering: Vec::new(),
        points: Some(points),
    })
}

/// Where the file has its shapes, or `None` if it has neither shapes nor columns of coordinates.
fn geo_of(file: &ParquetRecordBatchReaderBuilder<File>) -> Result<Option<Geo>, Refusal> {
    let entries = file.metadata().file_metadata().key_value_metadata();
    let entry = entries.into_iter().flatten().find(|entry| entry.key == "geo");
    match entry {
        Some(entry) => geo(entry.value.as_deref().ok_or_else(|| refuse(DAMAGED))?).map(Some),
        None => Ok(points(file)),
    }
}

/// The place of each row of a batch of a file with columns of coordinates.
fn places(batch: &RecordBatch, (longitude, latitude): (usize, usize)) -> Result<Vec<Option<(f64, f64)>>, Refusal> {
    let numbers = |column: usize| {
        let mut values = batch.column(column).clone();
        // Some programs store text as bytes. Read as such, those would be other numbers.
        if Column::kind(values.data_type()) == "Binary" {
            values = cast(&values, &DataType::Utf8).map_err(damaged)?;
        }
        let kind = Column::kind(values.data_type());
        let texts = match kind {
            "Integer(Boolean)" => vec![String::new(); values.len()],
            _ => texts(&values, kind)?,
        };
        Ok::<_, Refusal>(texts.into_iter().map(|text| text.trim().parse::<f64>().ok()))
    };
    Ok(numbers(longitude)?
        .zip(numbers(latitude)?)
        .map(|(longitude, latitude)| degrees(longitude, latitude))
        .collect())
}

/// The shapes of a column of WKB, as text.
fn well_known_texts(column: &ArrayRef) -> Result<Vec<Option<String>>, Refusal> {
    let shapes = cast(column, &DataType::LargeBinary).map_err(|_| refuse(NOT_WKB))?;
    let shapes = shapes.as_binary::<i64>();
    (0..shapes.len())
        .map(|row| {
            if shapes.is_null(row) {
                return Ok(None);
            }
            let wkb = shapes.value(row);
            // Extended WKB marks a height or a system in the high bits of the type.
            let is_extended =
                matches!(wkb, [0, high, ..] if *high >= 0x20) || matches!(wkb, [1, _, _, _, high, ..] if *high >= 0x20);
            if is_extended {
                return Err(refuse(NOT_WKB));
            }
            Wkb(wkb).to_wkt().map(Some).map_err(damaged)
        })
        .collect()
}

/// The columns that an attribute table holds, which binary ones are not, and how each is described in it.
fn kept<'a>(file: &ParquetRecordBatchReaderBuilder<File>, columns: &'a [Column]) -> (Vec<&'a Column>, Vec<Field>) {
    let fields = file.schema().fields();
    let kept: Vec<&Column> = columns.iter().filter(|column| column.kind != "Binary").collect();
    let described = kept
        .iter()
        // With its metadata, which marks types such as UUID and JSON.
        .map(|column| {
            let field = fields[column.number].as_ref().clone();
            field.with_name(&column.name).with_nullable(true)
        })
        .collect();
    (kept, described)
}

/// Writes the attribute table: every row with its values as they are, without binary columns.
pub fn table(source: &str, table: &str) -> Result<(), Refusal> {
    let file = open(source)?;
    let geo = geo_of(&file)?.ok_or_else(|| refuse(NO_COORDINATES))?;
    let (shapes, columns) = columns(&file, Some(&geo))?;
    let (kept, mut described) = kept(&file, &columns);
    let shape = free_name(&geo.column, kept.iter().map(|column| column.name.as_str()));
    described.push(Field::new(&shape, DataType::Binary, true));
    let mut output = Output::create(table, described, Some(&shape), geo.definition.as_ref(), &geo.about)?;
    for batch in file.with_batch_size(ROWS_AT_ONCE).build().map_err(damaged)? {
        let batch = batch.map_err(damaged)?;
        let mut values: Vec<ArrayRef> = kept.iter().map(|column| batch.column(column.number).clone()).collect();
        values.push(match (shapes, geo.points) {
            (Some(shapes), _) => cast(batch.column(shapes), &DataType::Binary).map_err(|_| refuse(NOT_WKB))?,
            (None, Some(points)) => {
                let shapes: Vec<Option<Vec<u8>>> = places(&batch, points)?
                    .into_iter()
                    .map(|place| place.map(wkb))
                    .collect();
                Arc::new(shapes.iter().map(Option::as_deref).collect::<BinaryArray>())
            }
            (None, None) => return Err(refuse(DAMAGED)),
        });
        output.write(values)?;
    }
    output.finish()?;
    Ok(())
}

/// Writes every row of a file as a table without places, with its values as they are and no binary columns.
pub fn plain(source: &str, table: &str) -> Result<Table, Refusal> {
    let file = open(source)?;
    let (_, columns) = columns(&file, None)?;
    let (kept, described) = kept(&file, &columns);
    if kept.is_empty() {
        return Err(refuse(NO_COORDINATES));
    }
    // Every column of the original, also one that the table cannot hold.
    let described_columns = columns
        .iter()
        .map(|column| (column.name.clone(), column.kind.to_owned()))
        .collect();
    let mut output = Output::create(table, described, None, None, &[])?;
    let mut rows = 0;
    for batch in file.with_batch_size(ROWS_AT_ONCE).build().map_err(damaged)? {
        let batch = batch.map_err(damaged)?;
        output.write(kept.iter().map(|column| batch.column(column.number).clone()).collect())?;
        rows += i64::try_from(batch.num_rows()).map_err(damaged)?;
    }
    output.finish()?;
    Ok(Table {
        columns: described_columns,
        rows,
        skipped: None,
        coordinates: None,
        shape: String::new(),
        crs: String::new(),
        system: String::new(),
    })
}

/// The number of the column of shapes, if there is one, and every other column that says something of its own.
fn columns(
    file: &ParquetRecordBatchReaderBuilder<File>,
    geo: Option<&Geo>,
) -> Result<(Option<usize>, Vec<Column>), Refusal> {
    let fields = file.schema().fields().clone();
    let shapes = match geo {
        None => None,
        Some(geo) if geo.points.is_some() => None,
        Some(geo) => {
            let found = fields.iter().position(|field| *field.name() == geo.column);
            Some(found.ok_or_else(|| refuse(DAMAGED))?)
        }
    };
    let others: Vec<(usize, &Field)> = fields
        .iter()
        .enumerate()
        .filter(|(number, field)| {
            Some(*number) != shapes && !geo.is_some_and(|geo| geo.covering.contains(field.name()))
        })
        .map(|(number, field)| (number, field.as_ref()))
        .collect();
    let columns = names(others.iter().map(|(_, field)| field.name().clone()))?
        .into_iter()
        .zip(others)
        .map(|(name, (number, field))| Column {
            number,
            name,
            kind: Column::kind(field.data_type()),
        })
        .collect();
    Ok((shapes, columns))
}

/// Reads all rows without writing them, to know how much room the table needs.
/// Counts the rows. With `any`, also of a file without places, which becomes a table and no map.
pub fn measure(source: &str, any: bool) -> Result<Measure, Refusal> {
    let (table, bytes, has_places) = walk(source, None, false, any)?;
    let rows: u64 = table.rows.try_into().map_err(damaged)?;
    let skipped = table.skipped.map_or(Ok(0), u64::try_from).map_err(damaged)?;
    Ok(Measure {
        placed: has_places.then(|| rows.saturating_sub(skipped)),
        rows,
        columns: table.columns.len() as u64,
        names: table.columns.iter().map(|(name, _)| name.len() as u64).sum(),
        bytes,
    })
}

pub fn read(source: &str, table: &str, numbered: bool) -> Result<Table, Refusal> {
    Ok(walk(source, Some(table), numbered, false)?.0)
}

/// Goes through the file, and gives what it holds, the size of its text and whether it has places. A table for
/// the map cannot be written without them, and without `any` such a file is refused before it is read.
fn walk(source: &str, table: Option<&str>, numbered: bool, any: bool) -> Result<(Table, u64, bool), Refusal> {
    let file = open(source)?;
    let geo = geo_of(&file)?;
    if geo.is_none() && !any {
        return Err(refuse(NO_COORDINATES));
    }
    let (shapes, columns) = columns(&file, geo.as_ref())?;
    let has_places = geo.is_some();
    let points = geo.as_ref().and_then(|geo| geo.points);
    let coordinates = points.map(|(longitude, latitude)| {
        let fields = file.schema().fields();
        [fields[longitude].name().clone(), fields[latitude].name().clone()]
    });
    let shown: Vec<&Column> = columns.iter().filter(|column| column.kind != "Binary").collect();

    let header: Vec<(&str, &str)> = shown.iter().map(|column| (column.name.as_str(), column.kind)).collect();
    let mut writer = Writer::create(table, &header, numbered)?;
    let most = std::fs::metadata(source)?
        .len()
        .saturating_mul(MOST_EXPANSION)
        .max(1 << 30);
    let (mut rows, mut skipped) = (0, 0);
    for batch in file.with_batch_size(ROWS_AT_ONCE).build().map_err(damaged)? {
        let batch = batch.map_err(damaged)?;
        let shapes = match (shapes, points) {
            (Some(shapes), _) => well_known_texts(batch.column(shapes))?,
            (None, Some(points)) => places(&batch, points)?
                .into_iter()
                .map(|place| place.map(|(x, y)| format!("POINT ({x} {y})")))
                .collect(),
            // Only counted, for a table without places.
            (None, None) => vec![None; batch.num_rows()],
        };
        let values = shown
            .iter()
            .map(|column| texts(batch.column(column.number), column.kind))
            .collect::<Result<Vec<_>, _>>()?;
        for (row, shape) in shapes.iter().enumerate() {
            // As in a CSV file, a row without usable coordinates is left out of the map. The attribute table keeps it,
            // so it counts towards the room.
            if shape.is_none() && points.is_some() {
                skipped += 1;
                writer.left_out(values.iter().map(|column| column[row].as_str()));
                continue;
            }
            writer.numbered_row(
                rows as u64 + row as u64 + 1,
                shape.as_deref().unwrap_or_default(),
                values.iter().map(|column| column[row].as_str()),
            )?;
        }
        rows += i64::try_from(batch.num_rows()).map_err(damaged)?;
        // Before the room is reserved, nothing else stops a file that goes on for hours.
        if table.is_none() && writer.bytes > most {
            return Err(refuse(TOO_LARGE));
        }
    }
    let bytes = writer.finish()?;
    let found = Table {
        columns: columns
            .iter()
            .map(|column| (column.name.clone(), column.kind.to_owned()))
            .collect(),
        rows,
        skipped: points.map(|_| skipped),
        coordinates,
        shape: geo.as_ref().map_or_else(String::new, |geo| geo.shape.clone()),
        crs: geo.as_ref().map_or_else(String::new, |geo| geo.crs.clone()),
        system: geo.map_or_else(String::new, |geo| geo.system),
    };
    Ok((found, bytes, has_places))
}
