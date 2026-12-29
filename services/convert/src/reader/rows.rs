//! Lists where each row is in a features file, so that one row can be found without reading them all.

use std::fs::File;

use geotrove_features::{FeatureError, Features, OnDisk, index_rows};
use parquet::file::reader::{FileReader, SerializedFileReader};

use super::{Refusal, refuse};

const DAMAGED: &str = "The shapes of this file could not be indexed";

/// Writes the list for the features of a layer, whose rows the attribute table counts.
pub fn index(features: &str, table: &str, list: &str) -> Result<(), Refusal> {
    let damaged = |_| refuse(DAMAGED);
    let table = SerializedFileReader::new(File::open(table)?).map_err(|_| refuse(DAMAGED))?;
    let rows = u64::try_from(table.metadata().file_metadata().num_rows()).map_err(|_| refuse(DAMAGED))?;
    let mut features = Features::open(OnDisk::open(features)?).map_err(damaged)?;
    let output = File::options().read(true).write(true).create_new(true).open(list)?;
    index_rows(&mut features, rows, &output).map_err(|error| match error {
        // The text of the error tells the runner whether the disk was full.
        FeatureError::Read(error) => Refusal::Io(error),
        FeatureError::Damaged(_) => refuse(DAMAGED),
    })
}
