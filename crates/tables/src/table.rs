//! Reads the columns of a table, one row group after another.

use std::ops::Range;

use arrow_schema::Schema;
use bytes::{Buf, Bytes};
use parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReader, ParquetRecordBatchReaderBuilder, RowSelection,
};
use parquet::arrow::{ArrowStringType, ProjectionMask};
use parquet::errors::ParquetError;
use parquet::file::metadata::RowGroupMetaData;
use parquet::file::reader::{ChunkReader, Length};

use crate::cell::{Kind, Values};
use crate::{TableError, refused};

/// What the rows that are looked at together should take, and how many there are at most.
const BATCH_BYTES: i64 = 16 << 20;
const BATCH_ROWS: usize = 8192;
/// The same when every column is read. The sizes in the file are those of values that are stored once, however often
/// they are repeated, and a shape is copied into each of its rows. So only a few rows are read at once.
const WHOLE_ROWS: usize = 16;

/// Where a table is stored.
pub trait Source: Clone + Send + Sync + 'static {
    /// The size of the whole file.
    fn size(&self) -> u64;

    fn read(&self, range: Range<u64>) -> std::io::Result<Bytes>;
}

pub struct Column {
    pub name: String,
    pub(crate) kind: Kind,
    /// Its place in the file, among all columns.
    root: usize,
}

impl Column {
    /// `boolean`, `integer`, `number`, `date`, `time` or `text`.
    pub fn kind(&self) -> &'static str {
        self.kind.name()
    }
}

/// An opened table. It holds the header only.
pub struct Table<S> {
    source: S,
    header: ArrowReaderMetadata,
    columns: Vec<Column>,
}

/// What is made of the rows of a table, batch by batch.
pub(crate) trait Fold {
    /// `first_row` counts from the start of the table, unless only some rows are read. The columns come in the order
    /// in which they were asked for.
    fn batch(&mut self, first_row: u64, rows: usize, columns: &[Values]) -> Result<(), TableError>;
}

impl<S: Source> Table<S> {
    pub fn open(source: S) -> Result<Self, TableError> {
        let options = ArrowReaderOptions::new()
            // Such texts point into the page they came from. Copies would let a short page fill the memory, with one
            // long text that many rows repeat.
            .with_arrow_string_type(Some(ArrowStringType::Utf8View));
        let whole = Fetched {
            source: source.clone(),
            parts: Vec::new(),
        };
        let header = ArrowReaderMetadata::load(&whole, options)?;
        if header.metadata().row_groups().iter().any(|group| group.num_rows() < 0) {
            return Err(TableError::Unsupported("a row group has fewer than no rows"));
        }
        let fields = header.schema().fields().iter().enumerate();
        let columns = fields
            .filter_map(|(root, field)| {
                Some(Column {
                    name: field.name().clone(),
                    kind: Kind::of(field.data_type())?,
                    root,
                })
            })
            .collect();
        Ok(Self {
            source,
            header,
            columns,
        })
    }

    /// The columns that can be asked about. Shapes, lists and the like cannot.
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// The names of all columns but the one with the shapes, in the order of the file.
    pub fn value_names(&self) -> Vec<String> {
        let shape = self.shape_column();
        let fields = self.schema().fields().iter().map(|field| field.name().clone());
        fields.filter(|name| Some(name) != shape.as_ref()).collect()
    }

    /// All columns of the file, also those that cannot be asked about.
    pub(crate) fn schema(&self) -> &Schema {
        self.header.schema()
    }

    /// The name of the column with the shapes, as GeoParquet tells it.
    pub(crate) fn shape_column(&self) -> Option<String> {
        let entries = self.header.metadata().file_metadata().key_value_metadata()?;
        let geo = entries.iter().find(|entry| entry.key == "geo")?.value.as_ref()?;
        let geo: serde_json::Value = serde_json::from_str(geo).ok()?;
        geo["primary_column"].as_str().map(str::to_owned)
    }

    /// Every column of one row group, batch by batch.
    pub(crate) fn whole_group(&self, group: usize) -> Result<ParquetRecordBatchReader, TableError> {
        let about = self.header.metadata().row_group(group);
        let leaves: Vec<usize> = (0..self.header.parquet_schema().num_columns()).collect();
        let builder =
            ParquetRecordBatchReaderBuilder::new_with_metadata(self.fetch(about, &leaves)?, self.header.clone());
        let builder = builder
            .with_row_groups(vec![group])
            .with_batch_size(batch_rows(about, &leaves).min(WHOLE_ROWS));
        Ok(builder.build()?)
    }

    pub fn rows(&self) -> u64 {
        self.group_rows().sum()
    }

    pub(crate) fn find(&self, field: &str, name: &str) -> Result<usize, TableError> {
        let found = self.columns.iter().position(|column| column.name == name);
        found.ok_or_else(|| {
            refused(
                field,
                "This layer has no such column that can be asked about. Ask for rows without `columns` to see the \
                 names of its columns.",
            )
        })
    }

    /// How many rows each row group has.
    pub(crate) fn group_rows(&self) -> impl Iterator<Item = u64> {
        let groups = self.header.metadata().row_groups().iter();
        groups.map(|group| group.num_rows().unsigned_abs())
    }

    /// Hands every row to `fold`.
    pub(crate) fn scan(&self, read: &[usize], fold: &mut impl Fold) -> Result<(), TableError> {
        let mut first_row = 0;
        for (group, rows) in self.group_rows().enumerate() {
            self.group(group, None, read, first_row, fold)?;
            first_row += rows;
        }
        Ok(())
    }

    /// Hands the rows of one group to `fold`, or some of them.
    pub(crate) fn group(
        &self,
        group: usize,
        only: Option<Vec<Range<usize>>>,
        read: &[usize],
        mut first_row: u64,
        fold: &mut impl Fold,
    ) -> Result<(), TableError> {
        let about = self.header.metadata().row_group(group);
        let rows = usize::try_from(about.num_rows()).map_err(|_| TableError::Unsupported("too many rows"))?;
        if rows == 0 {
            return Ok(());
        }
        let order: Vec<usize> = read.iter().map(|&column| self.columns[column].root).collect();
        let mut roots = order.clone();
        roots.sort_unstable();
        let schema = self.header.parquet_schema();
        let leaves: Vec<usize> = (0..schema.num_columns())
            .filter(|&leaf| roots.contains(&schema.get_column_root_idx(leaf)))
            .collect();

        let mut reader =
            ParquetRecordBatchReaderBuilder::new_with_metadata(self.fetch(about, &leaves)?, self.header.clone())
                .with_row_groups(vec![group])
                .with_projection(ProjectionMask::roots(schema, roots.iter().copied()))
                .with_batch_size(batch_rows(about, &leaves));
        if let Some(only) = only {
            reader = reader.with_row_selection(RowSelection::from_consecutive_ranges(only.into_iter(), rows));
        }
        for batch in reader.build()? {
            let batch = batch?;
            let columns = order
                .iter()
                .map(|root| {
                    let place = roots.binary_search(root).unwrap_or_default();
                    Values::new(batch.column(place))
                })
                .collect::<Result<Vec<_>, _>>()?;
            fold.batch(first_row, batch.num_rows(), &columns)?;
            first_row += batch.num_rows() as u64;
        }
        Ok(())
    }

    /// Gets each column of a row group at once, because the reader asks for many small pieces.
    fn fetch(&self, group: &RowGroupMetaData, leaves: &[usize]) -> Result<Fetched<S>, TableError> {
        let parts = leaves
            .iter()
            .map(|&leaf| {
                let (start, length) = group.column(leaf).byte_range();
                Ok((start, self.source.read(start..start.saturating_add(length))?))
            })
            .collect::<Result<_, TableError>>()?;
        Ok(Fetched {
            source: self.source.clone(),
            parts,
        })
    }
}

/// How many rows to look at together, so that long texts do not add up.
fn batch_rows(group: &RowGroupMetaData, leaves: &[usize]) -> usize {
    let sizes = leaves.iter().map(|&leaf| group.column(leaf).uncompressed_size());
    let bytes = sizes.fold(0, i64::saturating_add);
    let each_row = (bytes / group.num_rows().max(1)).max(1);
    usize::try_from(BATCH_BYTES / each_row)
        .unwrap_or(1)
        .clamp(1, BATCH_ROWS)
}

/// A file of which some parts are here already, each with where it starts.
struct Fetched<S> {
    source: S,
    parts: Vec<(u64, Bytes)>,
}

impl<S> Fetched<S> {
    /// What is here from `start` on.
    fn part(&self, start: u64) -> Option<Bytes> {
        self.parts.iter().find_map(|(first, bytes)| {
            let skipped = usize::try_from(start.checked_sub(*first)?).ok()?;
            (skipped < bytes.len()).then(|| bytes.slice(skipped..))
        })
    }
}

impl<S: Source> Length for Fetched<S> {
    fn len(&self) -> u64 {
        self.source.size()
    }
}

impl<S: Source> ChunkReader for Fetched<S> {
    type T = bytes::buf::Reader<Bytes>;

    fn get_read(&self, start: u64) -> Result<Self::T, ParquetError> {
        // Only the header, at the end of the file, is read without being fetched first.
        let part = match self.part(start) {
            Some(part) => part,
            None => self.source.read(start..self.source.size())?,
        };
        Ok(part.reader())
    }

    fn get_bytes(&self, start: u64, length: usize) -> Result<Bytes, ParquetError> {
        match self.part(start) {
            Some(part) if length <= part.len() => Ok(part.slice(..length)),
            _ => Ok(self.source.read(start..start.saturating_add(length as u64))?),
        }
    }
}
