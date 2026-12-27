//! What tippecanoe notes about its output, at the start of a PMTiles file.

use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use flate2::bufread::GzDecoder;
use serde::Deserialize;

/// The notes grow with the number of columns only.
const LONGEST: u64 = 64 * 1024 * 1024;

const GZIP: u8 = 2;

#[derive(Debug, PartialEq)]
pub struct Notes {
    pub minzoom: u8,
    pub maxzoom: u8,
    /// Tiles from this zoom level on leave out no shape for lack of room. Nothing if even the last
    /// level does.
    pub complete_from: Option<u8>,
}

#[derive(Deserialize)]
struct Metadata {
    /// One for each zoom level from 0. Missing if there is nothing to say about any of them.
    #[serde(default)]
    strategies: Vec<Dropped>,
}

/// How many shapes one zoom level lacks, summed over its tiles.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Dropped {
    dropped_by_rate: u64,
    dropped_as_needed: u64,
}

impl Notes {
    /// Leaves out the list of tiles, which can be too long for the memory. That is why this does not
    /// use `tippecanoe-decode`.
    pub fn read(path: &Path) -> io::Result<Self> {
        // A sandboxed program made it, so it may be anything.
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(io::Error::other("the output is not a plain file"));
        }
        let mut file = File::open(path)?;
        let mut header = [0; 102];
        file.read_exact(&mut header)?;
        if !header.starts_with(b"PMTiles\x03") || header[97] != GZIP {
            return Err(io::Error::other("the output is not a PMTiles file"));
        }
        let [start, length] = [24, 32].map(|at| u64::from_le_bytes(std::array::from_fn(|byte| header[at + byte])));
        file.seek(SeekFrom::Start(start))?;
        let unpacked = GzDecoder::new(BufReader::new(file.take(length))).take(LONGEST);
        let metadata: Metadata = serde_json::from_reader(BufReader::new(unpacked))?;
        let (minzoom, maxzoom) = (header[100], header[101]);
        Ok(Self {
            minzoom,
            maxzoom,
            complete_from: complete_from(minzoom, maxzoom, &metadata.strategies),
        })
    }
}

fn complete_from(minzoom: u8, maxzoom: u8, levels: &[Dropped]) -> Option<u8> {
    let lacks_shapes = |zoom: &u8| {
        let level = levels.get(usize::from(*zoom));
        level.is_some_and(|level| level.dropped_by_rate > 0 || level.dropped_as_needed > 0)
    };
    match (minzoom..=maxzoom).rev().find(lacks_shapes) {
        Some(zoom) if zoom == maxzoom => None,
        Some(zoom) => Some(zoom + 1),
        None => Some(minzoom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shapes_are_there_after_the_last_level_that_lacks_some() {
        let complete_from = |metadata: &str| {
            let metadata: Metadata = serde_json::from_str(metadata).unwrap();
            complete_from(0, 2, &metadata.strategies)
        };
        assert_eq!(complete_from(r#"{"name":"x"}"#), Some(0));
        assert_eq!(complete_from(r#"{"strategies":[{},{"tiny_polygons":3},{}]}"#), Some(0));
        assert_eq!(
            complete_from(r#"{"strategies":[{"dropped_by_rate":9},{"dropped_as_needed":3},{}]}"#),
            Some(2)
        );
        assert_eq!(complete_from(r#"{"strategies":[{},{},{"dropped_as_needed":3}]}"#), None);
    }
}
