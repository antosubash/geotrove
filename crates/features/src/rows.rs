//! Which position in the file each row has. The index orders shapes by where they lie, so without this a row could only
//! be found by reading the whole file.
//!
//! The list holds 8 bytes for each row, in the order of the rows: the position as a little-endian number, or all ones
//! for a row without a shape.

use std::io::{self, Write};

use crate::{Damaged, FeatureError, Features, Source};

const WITHOUT_SHAPE: u64 = u64::MAX;
const ENTRY: u64 = 8;

/// Writes the list for a file of `rows` rows.
pub fn index_rows<S: Source>(
    features: &mut Features<S>,
    rows: u64,
    output: &mut impl Write,
) -> Result<(), FeatureError> {
    if features.count() > rows {
        return Err(Damaged("there are more shapes than rows"));
    }
    let rows = usize::try_from(rows).map_err(|_| Damaged("there are too many rows"))?;
    let mut positions = vec![WITHOUT_SHAPE; rows];
    let count = features.count();
    let mut start = 0;
    while start < count {
        let end = count.min(start + crate::MOST_FEATURES as u64);
        for (position, place) in (start..end).zip(features.places(start..end)?) {
            let row = features.row_at(place)?;
            let entry = usize::try_from(row - 1).ok().and_then(|row| positions.get_mut(row));
            match entry {
                Some(entry) if *entry == WITHOUT_SHAPE => *entry = position,
                _ => return Err(Damaged("a row number is wrong")),
            }
        }
        start = end;
    }
    for position in positions {
        output.write_all(&position.to_le_bytes())?;
    }
    output.flush()?;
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
