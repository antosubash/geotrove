//! Lists where each row is in a features file, so that one row can be found without reading them all.

use std::fs::File;
use std::io::{self, BufWriter};
use std::ops::Range;
use std::os::unix::fs::FileExt;
use std::sync::Arc;

use bytes::Bytes;
use geotrove_features::{FeatureError, Features, Source, index_rows};
use parquet::file::reader::{FileReader, SerializedFileReader};

use super::{Refusal, refuse};

const DAMAGED: &str = "The shapes of this file could not be indexed";

#[derive(Clone)]
struct OnDisk {
    file: Arc<File>,
    size: u64,
}

impl Source for OnDisk {
    fn size(&self) -> u64 {
        self.size
    }

    fn read(&self, range: Range<u64>) -> io::Result<Bytes> {
        let mut bytes = vec![0; usize::try_from(range.end - range.start).map_err(io::Error::other)?];
        self.file.read_exact_at(&mut bytes, range.start)?;
        Ok(bytes.into())
    }
}

/// Writes the list for the features of a layer, whose rows the attribute table counts.
pub fn index(features: &str, table: &str, list: &str) -> Result<(), Refusal> {
    let damaged = |_| refuse(DAMAGED);
    let table = SerializedFileReader::new(File::open(table)?).map_err(|_| refuse(DAMAGED))?;
    let rows = u64::try_from(table.metadata().file_metadata().num_rows()).map_err(|_| refuse(DAMAGED))?;
    let file = File::open(features)?;
    let size = file.metadata()?.len();
    let source = OnDisk {
        file: Arc::new(file),
        size,
    };
    let mut features = Features::open(source).map_err(damaged)?;
    let mut output = BufWriter::new(File::create_new(list)?);
    index_rows(&mut features, rows, &mut output).map_err(|error| match error {
        // The text of the error tells the runner whether the disk was full.
        FeatureError::Read(error) => Refusal::Io(error),
        FeatureError::Damaged(_) => refuse(DAMAGED),
    })
}
