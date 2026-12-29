//! Which position in the file each row has. The index orders shapes by where they lie, so without this a row could only
//! be found by reading the whole file.
//!
//! The list holds 8 bytes for each row, in the order of the rows: the position as a little-endian number, or all ones
//! for a row without a shape.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::FileExt;

use crate::{Damaged, FeatureError, Features, Source};

const WITHOUT_SHAPE: u64 = u64::MAX;
const ENTRY: u64 = 8;

/// Writes the list for a file of `rows` rows. It is written to its place in the file, not collected in memory.
pub fn index_rows<S: Source>(features: &mut Features<S>, rows: u64, output: &File) -> Result<(), FeatureError> {
    if features.count() > rows {
        return Err(Damaged("there are more shapes than rows"));
    }
    let mut filled = BufWriter::new(output);
    for _ in 0..rows {
        filled.write_all(&WITHOUT_SHAPE.to_le_bytes())?;
    }
    filled.flush()?;
    let count = features.count();
    let mut start = 0;
    while start < count {
        let end = count.min(start + crate::MOST_FEATURES as u64);
        for (position, place) in (start..end).zip(features.places(start..end)?) {
            let row = features.row_at(place)?;
            if row > rows {
                return Err(Damaged("a row number is wrong"));
            }
            let mut entry = [0; 8];
            output.read_exact_at(&mut entry, (row - 1) * ENTRY)?;
            if u64::from_le_bytes(entry) != WITHOUT_SHAPE {
                return Err(Damaged("a row number is there twice"));
            }
            output.write_all_at(&position.to_le_bytes(), (row - 1) * ENTRY)?;
        }
        start = end;
    }
    Ok(())
}

/// How many rows a list is for.
pub fn rows_in(list: &impl Source) -> u64 {
    list.size() / ENTRY
}

/// The position of the shape of a row, from 1. Nothing for a row that has none, or that there is not.
pub fn position_of(list: &impl Source, row: u64) -> io::Result<Option<u64>> {
    if row == 0 || row > rows_in(list) {
        return Ok(None);
    }
    let bytes = list.read((row - 1) * ENTRY..row * ENTRY)?;
    let bytes: [u8; 8] = bytes.as_ref().try_into().map_err(|_| io::ErrorKind::UnexpectedEof)?;
    Ok(Some(u64::from_le_bytes(bytes)).filter(|position| *position != WITHOUT_SHAPE))
}
