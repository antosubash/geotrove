//! Reads the columns of a table, one row group after another, within bounds on memory and time.
//!
//! A program that broke out of its limits in the converter could have written this file. So its header is checked, and
//! every page says how large it is unpacked, before anything is unpacked.

use std::future::Future;
use std::ops::Range;
use std::sync::Arc;

use arrow_array::RecordBatch;
use bytes::Bytes;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt};
use parquet::DecodeResult;
use parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReaderBuilder, RowSelection,
};
use parquet::arrow::{ArrowStringType, ProjectionMask};
use parquet::basic::Encoding;
use parquet::errors::ParquetError;
use parquet::file::metadata::{PageIndexPolicy, ParquetMetaData, ParquetMetaDataPushDecoder};
use parquet::file::reader::{ChunkReader, Length};
use tokio::time::Instant;

use crate::cell::{Kind, Values};
use crate::{TableError, refused};

/// What the header of a file may take. It grows with columns times row groups.
const MOST_HEADER: u64 = 64 << 20;
/// The end of a file, which holds the header of most tables.
const FIRST_READ: u64 = 64 << 10;
/// The most bytes of one row group that are fetched. The converter ends a group after 64 MiB.
const MOST_FETCHED: u64 = 128 << 20;
/// The most that the largest page of each column that is read may take together, once unpacked.
const MOST_UNPACKED: u64 = 64 << 20;
/// What the rows that are looked at together should take, and how many there are at most.
const BATCH_BYTES: u64 = 16 << 20;
const BATCH_ROWS: usize = 8192;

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
pub struct Table {
    store: Arc<dyn ObjectStore>,
    path: Path,
    header: ArrowReaderMetadata,
    columns: Vec<Column>,
}

/// What is made of the rows of a table, batch by batch.
pub(crate) trait Fold: Send + 'static {
    /// `first_row` counts from the start of the table, unless only some rows are read. The columns come in the order
    /// in which they were asked for.
    fn batch(&mut self, first_row: u64, rows: usize, columns: &[Values]) -> Result<(), TableError>;
}

impl Table {
    /// `size` is that of the file.
    pub async fn open(
        store: Arc<dyn ObjectStore>,
        path: Path,
        size: u64,
        deadline: Instant,
    ) -> Result<Self, TableError> {
        let header = before(deadline, read_header(&store, &path, size)).await?;
        let options = ArrowReaderOptions::new()
            // Such texts point into the page they came from. Copies would let a short page fill the memory, with one
            // long text that many rows repeat.
            .with_arrow_string_type(Some(ArrowStringType::Utf8View));
        let (header, columns) = decoding(move || {
            let header = ArrowReaderMetadata::try_new(Arc::new(header), options)?;
            let columns = columns(&header);
            Ok((header, columns))
        })
        .await?;
        Ok(Self {
            store,
            path,
            header,
            columns,
        })
    }

    /// The columns that can be asked about. Shapes, lists and the like cannot.
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    pub fn rows(&self) -> u64 {
        (0..self.groups()).map(|group| self.group_rows(group)).sum()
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

    fn metadata(&self) -> &Arc<ParquetMetaData> {
        self.header.metadata()
    }

    pub(crate) fn groups(&self) -> usize {
        self.metadata().num_row_groups()
    }

    pub(crate) fn group_rows(&self, group: usize) -> u64 {
        // A header that claims fewer than no rows was refused.
        self.metadata().row_group(group).num_rows().unsigned_abs()
    }

    /// Hands every row to `fold`.
    pub(crate) async fn scan<F: Fold>(&self, read: &[usize], mut fold: F, deadline: Instant) -> Result<F, TableError> {
        let mut first_row = 0;
        for group in 0..self.groups() {
            fold = self.group(group, None, read, first_row, fold, deadline).await?;
            first_row += self.group_rows(group);
        }
        Ok(fold)
    }

    /// Hands the rows of one group to `fold`, or some of them.
    pub(crate) async fn group<F: Fold>(
        &self,
        group: usize,
        only: Option<Vec<Range<usize>>>,
        read: &[usize],
        first_row: u64,
        mut fold: F,
        deadline: Instant,
    ) -> Result<F, TableError> {
        let rows = usize::try_from(self.group_rows(group)).map_err(|_| TableError::TooLarge)?;
        if rows == 0 {
            return Ok(fold);
        }
        let mut roots: Vec<usize> = read.iter().map(|&column| self.columns[column].root).collect();
        let order = roots.clone();
        roots.sort_unstable();
        let schema = self.header.parquet_schema();
        let leaves: Vec<usize> = (0..schema.num_columns())
            .filter(|&leaf| roots.contains(&schema.get_column_root_idx(leaf)))
            .collect();

        let chunks = before(deadline, self.fetch(group, &leaves)).await?;
        let (header, metadata) = (self.header.clone(), self.metadata().clone());
        decoding(move || {
            let batch_rows = check_pages(&metadata, group, &leaves, &chunks)?;
            let mask = ProjectionMask::roots(header.parquet_schema(), roots.iter().copied());
            let mut reader = ParquetRecordBatchReaderBuilder::new_with_metadata(chunks, header)
                .with_row_groups(vec![group])
                .with_projection(mask)
                .with_batch_size(batch_rows);
            if let Some(only) = only {
                reader = reader.with_row_selection(RowSelection::from_consecutive_ranges(only.into_iter(), rows));
            }
            let mut first_row = first_row;
            for batch in reader.build()? {
                // Nobody may be waiting any more, and the work holds a place that others need.
                if Instant::now() >= deadline {
                    return Err(TableError::TooSlow);
                }
                let batch: RecordBatch = batch?;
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
            Ok(fold)
        })
        .await
    }

    async fn fetch(&self, group: usize, leaves: &[usize]) -> Result<Chunks, TableError> {
        let group = self.metadata().row_group(group);
        let ranges: Vec<Range<u64>> = leaves
            .iter()
            .map(|&leaf| {
                let (start, length) = group.column(leaf).byte_range();
                start..start.saturating_add(length)
            })
            .collect();
        let total = ranges
            .iter()
            .fold(0u64, |total, range| total.saturating_add(range.end - range.start));
        if total > MOST_FETCHED {
            return Err(TableError::TooLarge);
        }
        let mut chunks = Vec::with_capacity(ranges.len());
        for range in ranges {
            let bytes = self.store.get_range(&self.path, range.clone()).await?;
            chunks.push((range.start, bytes));
        }
        Ok(Chunks(chunks))
    }
}

async fn before<T>(deadline: Instant, work: impl Future<Output = Result<T, TableError>>) -> Result<T, TableError> {
    tokio::time::timeout_at(deadline, work)
        .await
        .map_err(|_| TableError::TooSlow)?
}

/// Runs heavy work away from the requests. A panic of the reader on a broken file becomes an error.
async fn decoding<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, TableError> + Send + 'static,
) -> Result<T, TableError> {
    tokio::task::spawn_blocking(work).await?
}

async fn read_header(store: &Arc<dyn ObjectStore>, path: &Path, size: u64) -> Result<ParquetMetaData, TableError> {
    let mut decoder = ParquetMetaDataPushDecoder::try_new(size)?
        // Where each page starts, for `check_pages`.
        .with_offset_index_policy(PageIndexPolicy::Required)
        .with_column_index_policy(PageIndexPolicy::Skip);
    let end = size.saturating_sub(FIRST_READ)..size;
    decoder.push_range(end.clone(), store.get_range(path, end).await?)?;
    let mut fetched = 0u64;
    loop {
        let result;
        (decoder, result) = decoding(move || {
            let result = decoder.try_decode()?;
            Ok((decoder, result))
        })
        .await?;
        match result {
            DecodeResult::Data(metadata) => return check_header(metadata),
            DecodeResult::Finished => return Err(TableError::Unsupported("it has no header")),
            DecodeResult::NeedsData(ranges) => {
                for range in ranges {
                    fetched = fetched.saturating_add(range.end.saturating_sub(range.start));
                    if fetched > MOST_HEADER {
                        return Err(TableError::TooLarge);
                    }
                    decoder.push_range(range.clone(), store.get_range(path, range).await?)?;
                }
            }
        }
    }
}

/// Refuses what the converter never writes and the checks here do not expect.
fn check_header(metadata: ParquetMetaData) -> Result<ParquetMetaData, TableError> {
    // The other encodings can make much of a few bytes.
    let known = |encoding| {
        #[allow(deprecated)]
        let known = [
            Encoding::PLAIN,
            Encoding::PLAIN_DICTIONARY,
            Encoding::RLE_DICTIONARY,
            Encoding::RLE,
            Encoding::BIT_PACKED,
        ];
        known.contains(&encoding)
    };
    for group in metadata.row_groups() {
        if group.num_rows() < 0 {
            return Err(TableError::Unsupported("a row group has fewer than no rows"));
        }
        if !group.columns().iter().all(|column| column.encodings().all(known)) {
            return Err(TableError::Unsupported("a column has an unknown encoding"));
        }
    }
    Ok(metadata)
}

fn columns(header: &ArrowReaderMetadata) -> Vec<Column> {
    let fields = header.schema().fields().iter().enumerate();
    fields
        .filter_map(|(root, field)| {
            Some(Column {
                name: field.name().clone(),
                kind: Kind::of(field.data_type())?,
                root,
            })
        })
        .collect()
}

/// Checks how large the pages are once unpacked, and says how many rows can be looked at together.
fn check_pages(
    metadata: &ParquetMetaData,
    group: usize,
    leaves: &[usize],
    chunks: &Chunks,
) -> Result<usize, TableError> {
    let unsupported = || TableError::Unsupported("its pages are not where the header says");
    let rows = metadata.row_group(group).num_rows();
    let (mut largest_together, mut row_together) = (0u64, 0u64);
    for &leaf in leaves {
        let index = metadata.page_index();
        let pages = index
            .and_then(|index| index.page_locations(group, leaf))
            .ok_or_else(unsupported)?;
        let (start, _) = metadata.row_group(group).column(leaf).byte_range();
        let first = pages.first().ok_or_else(unsupported)?;
        let mut largest = 0;
        // The reader takes what comes before the first page as the dictionary.
        if u64::try_from(first.offset).ok() != Some(start) {
            largest = unpacked(chunks, start)?;
        }
        let mut row = 0;
        for (number, page) in pages.iter().enumerate() {
            let size = unpacked(chunks, u64::try_from(page.offset).map_err(|_| unsupported())?)?;
            largest = largest.max(size);
            let next = pages.get(number + 1).map_or(rows, |next| next.first_row_index);
            let page_rows = next.checked_sub(page.first_row_index).filter(|&rows| rows > 0);
            row = row.max(size / page_rows.ok_or_else(unsupported)?.unsigned_abs());
        }
        largest_together = largest_together.saturating_add(largest);
        row_together = row_together.saturating_add(row);
    }
    if largest_together > MOST_UNPACKED {
        return Err(TableError::TooLarge);
    }
    let fitting = usize::try_from(BATCH_BYTES / row_together.max(1)).unwrap_or(BATCH_ROWS);
    Ok(fitting.clamp(1, BATCH_ROWS))
}

/// How many bytes the page at `offset` takes once unpacked. The reader never unpacks more than that.
///
/// A page starts with a Thrift structure in the compact protocol. Its first field is the type of the page, and its
/// second one this size, both as a number with 7 bits to a byte.
fn unpacked(chunks: &Chunks, offset: u64) -> Result<u64, TableError> {
    let unsupported = || TableError::Unsupported("a page does not say how large it is");
    let mut bytes = chunks.from(offset).ok_or_else(unsupported)?.into_iter();
    // The number of a field follows from the one before it, and 5 stands for an integer of 32 bits.
    const NEXT_FIELD: u8 = 0x15;
    let mut field = || {
        if bytes.next()? != NEXT_FIELD {
            return None;
        }
        let mut number = 0u64;
        for shift in (0..35).step_by(7) {
            let byte = bytes.next()?;
            number |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                // Even numbers stand for positive ones.
                return number.is_multiple_of(2).then_some(number / 2);
            }
        }
        None
    };
    field().ok_or_else(unsupported)?;
    field().ok_or_else(unsupported)
}

/// The parts of a file that were fetched, each with where it starts.
struct Chunks(Vec<(u64, Bytes)>);

impl Chunks {
    /// What was fetched from `offset` to the end of its part.
    fn from(&self, offset: u64) -> Option<Bytes> {
        self.0.iter().find_map(|(start, bytes)| {
            let skipped = usize::try_from(offset.checked_sub(*start)?).ok()?;
            (skipped < bytes.len()).then(|| bytes.slice(skipped..))
        })
    }
}

impl Length for Chunks {
    fn len(&self) -> u64 {
        let ends = self.0.iter().map(|(start, bytes)| start + bytes.len() as u64);
        ends.max().unwrap_or(0)
    }
}

impl ChunkReader for Chunks {
    type T = bytes::buf::Reader<Bytes>;

    fn get_read(&self, start: u64) -> Result<Self::T, ParquetError> {
        let missing = || ParquetError::EOF(format!("nothing was fetched at {start}"));
        Ok(bytes::Buf::reader(self.from(start).ok_or_else(missing)?))
    }

    fn get_bytes(&self, start: u64, length: usize) -> Result<Bytes, ParquetError> {
        let fetched = self.from(start).filter(|bytes| length <= bytes.len());
        let missing = || ParquetError::EOF(format!("{length} bytes at {start} were not fetched"));
        Ok(fetched.ok_or_else(missing)?.slice(..length))
    }
}
