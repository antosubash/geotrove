//! Writes the attribute table of a layer as GeoParquet 1.1, a few rows at a time.

use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::sync::Arc;

use arrow_array::builder::{
    BinaryBuilder, BooleanBuilder, Date32Builder, Float64Builder, Int16Builder, Int32Builder, Int64Builder,
    StringBuilder, TimestampMillisecondBuilder,
};
use arrow_array::timezone::Tz;
use arrow_array::types::Date32Type;
use arrow_array::{ArrayRef, RecordBatch};
use arrow_cast::parse::{Parser, string_to_datetime};
use arrow_schema::{DataType, Field, Schema, SchemaRef, TimeUnit};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use serde_json::{Value, json};

/// A row group stays in memory until it is written.
const GROUP_BYTES: usize = 64 * 1024 * 1024;
/// Rows that are collected before they are handed to the writer, and the size of their values.
const BATCH_ROWS: usize = 1024;
const BATCH_BYTES: usize = 8 * 1024 * 1024;
const ZONE: &str = "+00:00";

/// The first of `name`, `name_2`, `name_3` and so on that is not taken.
pub fn free_name<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: HashSet<String> = taken.into_iter().map(str::to_lowercase).collect();
    let mut free = name.to_owned();
    let mut copy = 1;
    while taken.contains(&free.to_lowercase()) {
        copy += 1;
        free = format!("{name}_{copy}");
    }
    free
}

pub struct Output {
    writer: ArrowWriter<File>,
    schema: SchemaRef,
}

impl Output {
    /// `fields` includes the column `shape`, which holds WKB, unless the table has no places. Without `crs`,
    /// coordinates are longitude and latitude on WGS 84.
    pub fn create(
        path: &str,
        fields: Vec<Field>,
        shape: Option<&str>,
        crs: Option<&Value>,
        more: &[(&str, Value)],
    ) -> io::Result<Self> {
        let mut about = json!({"encoding": "WKB", "geometry_types": []});
        if let Some(crs) = crs {
            about["crs"] = crs.clone();
        }
        for (key, value) in more {
            about[*key] = value.clone();
        }
        let geo = shape.map(|shape| {
            let geo = json!({"version": "1.1.0", "primary_column": shape, "columns": {shape: about}});
            vec![KeyValue::new("geo".to_owned(), geo.to_string())]
        });
        let settings = WriterProperties::builder()
            .set_compression(Compression::ZSTD(ZstdLevel::default()))
            .set_key_value_metadata(geo)
            .build();
        let schema = Arc::new(Schema::new(fields));
        let writer =
            ArrowWriter::try_new(File::create(path)?, schema.clone(), Some(settings)).map_err(io::Error::other)?;
        Ok(Self { writer, schema })
    }

    pub fn write(&mut self, columns: Vec<ArrayRef>) -> io::Result<()> {
        let batch = RecordBatch::try_new(self.schema.clone(), columns).map_err(io::Error::other)?;
        // The text of the error tells the runner whether the disk was full.
        let to_io = |error: parquet::errors::ParquetError| io::Error::other(error.to_string());
        self.writer.write(&batch).map_err(to_io)?;
        if self.writer.in_progress_size() > GROUP_BYTES {
            self.writer.flush().map_err(to_io)?;
        }
        Ok(())
    }

    pub fn finish(self) -> io::Result<()> {
        self.writer
            .close()
            .map(drop)
            .map_err(|error| io::Error::other(error.to_string()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Boolean,
    Int16,
    Int32,
    Int64,
    Float64,
    Date,
    /// Whether the times name their zone.
    DateTime {
        zoned: bool,
    },
    Text,
}

impl Kind {
    /// From the type and subtype that GDAL names.
    pub fn of(kind: &str, sub_type: Option<&str>) -> Self {
        match (kind, sub_type) {
            ("Integer", Some("Boolean")) => Self::Boolean,
            ("Integer", Some("Int16")) => Self::Int16,
            ("Integer", _) => Self::Int32,
            ("Integer64", _) => Self::Int64,
            // Also one that is declared narrower, because a GeoPackage may hold any number in it.
            ("Real", _) => Self::Float64,
            ("Date", _) => Self::Date,
            ("DateTime", _) => Self::DateTime { zoned: true },
            _ => Self::Text,
        }
    }

    fn data_type(self) -> DataType {
        match self {
            Self::Boolean => DataType::Boolean,
            Self::Int16 => DataType::Int16,
            Self::Int32 => DataType::Int32,
            Self::Int64 => DataType::Int64,
            Self::Float64 => DataType::Float64,
            Self::Date => DataType::Date32,
            Self::DateTime { zoned } => DataType::Timestamp(TimeUnit::Millisecond, zoned.then(|| ZONE.into())),
            Self::Text => DataType::Utf8,
        }
    }
}

pub enum Datum<'a> {
    Null,
    Integer(i64),
    Real(f64),
    Text(&'a str),
}

pub fn date(text: &str) -> Option<i32> {
    Date32Type::parse(text)
}

/// Milliseconds since 1970. A time without a zone counts as UTC.
pub fn date_time(text: &str) -> Option<i64> {
    let utc: Tz = "+00:00".parse().ok()?;
    string_to_datetime(&utc, text).ok().map(|time| time.timestamp_millis())
}

enum Builder {
    Boolean(BooleanBuilder),
    Int16(Int16Builder),
    Int32(Int32Builder),
    Int64(Int64Builder),
    Float64(Float64Builder),
    Date(Date32Builder),
    DateTime(TimestampMillisecondBuilder, bool),
    Text(StringBuilder),
}

impl Builder {
    fn new(kind: Kind) -> Self {
        match kind {
            Kind::Boolean => Self::Boolean(BooleanBuilder::new()),
            Kind::Int16 => Self::Int16(Int16Builder::new()),
            Kind::Int32 => Self::Int32(Int32Builder::new()),
            Kind::Int64 => Self::Int64(Int64Builder::new()),
            Kind::Float64 => Self::Float64(Float64Builder::new()),
            Kind::Date => Self::Date(Date32Builder::new()),
            Kind::DateTime { zoned } => Self::DateTime(TimestampMillisecondBuilder::new(), zoned),
            Kind::Text => Self::Text(StringBuilder::new()),
        }
    }

    /// Fails if the value does not fit the column.
    fn add(&mut self, cell: Datum) -> Option<()> {
        match (self, cell) {
            (Self::Boolean(column), Datum::Integer(value)) => column.append_value(value != 0),
            (Self::Int16(column), Datum::Integer(value)) => column.append_value(value.try_into().ok()?),
            (Self::Int32(column), Datum::Integer(value)) => column.append_value(value.try_into().ok()?),
            (Self::Int64(column), Datum::Integer(value)) => column.append_value(value),
            (Self::Float64(column), Datum::Real(value)) => column.append_value(value),
            (Self::Float64(column), Datum::Integer(value)) => column.append_value(value as f64),
            (Self::Date(column), Datum::Text(value)) => column.append_value(date(value)?),
            (Self::DateTime(column, _), Datum::Text(value)) => column.append_value(date_time(value)?),
            (Self::Text(column), Datum::Text(value)) => column.append_value(value),
            (Self::Text(column), Datum::Integer(value)) => column.append_value(value.to_string()),
            (Self::Text(column), Datum::Real(value)) => column.append_value(value.to_string()),
            (column, Datum::Null) => column.add_null(),
            _ => return None,
        }
        Some(())
    }

    fn add_null(&mut self) {
        match self {
            Self::Boolean(column) => column.append_null(),
            Self::Int16(column) => column.append_null(),
            Self::Int32(column) => column.append_null(),
            Self::Int64(column) => column.append_null(),
            Self::Float64(column) => column.append_null(),
            Self::Date(column) => column.append_null(),
            Self::DateTime(column, _) => column.append_null(),
            Self::Text(column) => column.append_null(),
        }
    }

    fn finish(&mut self) -> ArrayRef {
        match self {
            Self::Boolean(column) => Arc::new(column.finish()),
            Self::Int16(column) => Arc::new(column.finish()),
            Self::Int32(column) => Arc::new(column.finish()),
            Self::Int64(column) => Arc::new(column.finish()),
            Self::Float64(column) => Arc::new(column.finish()),
            Self::Date(column) => Arc::new(column.finish()),
            Self::DateTime(column, zoned) => {
                let times = column.finish();
                Arc::new(if *zoned { times.with_timezone(ZONE) } else { times })
            }
            Self::Text(column) => Arc::new(column.finish()),
        }
    }
}

/// A table that is written row by row, with the shapes, if it has places, in its last column.
pub struct Rows {
    output: Output,
    columns: Vec<Builder>,
    shapes: Option<BinaryBuilder>,
    rows: usize,
    bytes: usize,
}

impl Rows {
    pub fn create(path: &str, columns: &[(&str, Kind)], shape: Option<&str>, crs: Option<&Value>) -> io::Result<Self> {
        let shape = shape.map(|shape| free_name(shape, columns.iter().map(|(name, _)| *name)));
        let mut fields: Vec<Field> = columns
            .iter()
            .map(|(name, kind)| Field::new(*name, kind.data_type(), true))
            .collect();
        fields.extend(shape.iter().map(|shape| Field::new(shape, DataType::Binary, true)));
        Ok(Self {
            output: Output::create(path, fields, shape.as_deref(), crs, &[])?,
            columns: columns.iter().map(|(_, kind)| Builder::new(*kind)).collect(),
            shapes: shape.map(|_| BinaryBuilder::new()),
            rows: 0,
            bytes: 0,
        })
    }

    /// Gives `false` if a value does not fit its column, after which nothing more can be written.
    pub fn add<'a>(&mut self, cells: impl IntoIterator<Item = Datum<'a>>, shape: Option<&[u8]>) -> io::Result<bool> {
        for (column, cell) in self.columns.iter_mut().zip(cells) {
            if let Datum::Text(text) = cell {
                self.bytes += text.len();
            }
            if column.add(cell).is_none() {
                return Ok(false);
            }
        }
        self.bytes += shape.map_or(0, <[u8]>::len);
        if let Some(shapes) = &mut self.shapes {
            shapes.append_option(shape);
        }
        self.rows += 1;
        if self.rows == BATCH_ROWS || self.bytes >= BATCH_BYTES {
            self.flush()?;
        }
        Ok(true)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut columns: Vec<ArrayRef> = self.columns.iter_mut().map(Builder::finish).collect();
        if let Some(shapes) = &mut self.shapes {
            columns.push(Arc::new(shapes.finish()));
        }
        (self.rows, self.bytes) = (0, 0);
        self.output.write(columns)
    }

    pub fn finish(mut self) -> io::Result<()> {
        self.flush()?;
        self.output.finish()
    }
}
