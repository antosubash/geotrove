//! Finds shapes in the file that the converter wrote for a layer: FlatGeobuf in longitude and latitude, with an index
//! by area, and one shape for each row that has one. It knows nothing about users or access.
//!
//! A shape is named by its place in the file, its *position*, which the index makes cheap to jump to. So a page of
//! shapes reads only the parts of the file that hold them.
//!
//! A program that broke out of its limits in the converter could have written the file. So every length it names is
//! checked before memory is set aside, and reading it belongs in a process of its own, as for the attribute tables.

mod cache;
mod feature;
mod file;
mod process;
mod rows;
mod walk;

use std::io::{self, Read, Seek, SeekFrom};

use flatgeobuf::packed_r_tree::{NodeItem, PackedRTree};
use flatgeobuf::{ColumnType, size_prefixed_root_as_header};
pub use geotrove_tables::Source;

use crate::cache::Cached;
pub use crate::feature::Feature;
use crate::feature::Read as ReadFeature;
pub use crate::file::OnDisk;
pub use crate::process::{Asked, Task, answer_features};
pub use crate::rows::{index_rows, position_of, rows_in};
use crate::walk::Walk;

/// The most shapes in one page.
pub const MOST_FEATURES: usize = 1000;
/// A page ends early once its shapes take this much in the file, so that large ones do not fill the memory.
const MOST_PAGE_BYTES: u64 = 16 << 20;
/// The largest shape with its values that is given. A larger one is left out of a page, and counted.
const LARGEST_FEATURE: u64 = 64 << 20;
/// A page ends early once this much has been read for it, also if few shapes meet the box.
const MOST_READ_BYTES: u64 = 64 << 20;
/// The most columns, with the number of the row. The converter writes no more than 2,000.
const MOST_COLUMNS: usize = 2100;
/// What a shape that is too large counts towards what a page has read, so that many of them end it too.
const SKIPPED_BYTES: u64 = 64 << 10;
const LARGEST_HEADER: u32 = 10 << 20;
const MAGIC: [u8; 3] = *b"fgb";
/// The size of one node of the index: a box and a place.
const NODE: u64 = 40;

#[derive(Debug, thiserror::Error)]
pub enum FeatureError {
    #[error("cannot read the features: {0}")]
    Read(#[from] io::Error),
    #[error("not a features file of the converter: {0}")]
    Damaged(&'static str),
}

use FeatureError::Damaged;

/// West, south, east, north, in degrees. West is larger than east for a box across longitude 180.
pub type BoundingBox = [f64; 4];

pub(crate) struct Column {
    kind: ColumnType,
}

#[derive(Debug)]
pub struct Page {
    pub features: Vec<Feature>,
    /// How many shapes were too large to give.
    pub too_large: usize,
    /// How many shapes lie nowhere, because a coordinate is not a number.
    pub nowhere: usize,
    /// The position to ask for next, unless these were the last.
    pub next: Option<u64>,
}

/// An opened file. It holds the header only.
pub struct Features<S> {
    file: Cached<S>,
    columns: Vec<Column>,
    geometry: flatgeobuf::GeometryType,
    /// The box around all shapes, if the file says it.
    extent: Option<BoundingBox>,
    count: u64,
    node_size: u16,
    /// Where the index and the features begin.
    index: u64,
    data: u64,
}

impl<S: Source> Features<S> {
    pub fn open(source: S) -> Result<Self, FeatureError> {
        let size = source.size();
        let mut file = Cached::new(source);
        let mut start = [0; 12];
        file.read_exact(&mut start)?;
        if start[..3] != MAGIC || start[4..7] != MAGIC {
            return Err(Damaged("it does not begin as FlatGeobuf"));
        }
        let length = u32::from_le_bytes([start[8], start[9], start[10], start[11]]);
        if !(8..=LARGEST_HEADER).contains(&length) || u64::from(length) > size {
            return Err(Damaged("the length of the header is wrong"));
        }
        let mut bytes = start[8..].to_vec();
        bytes.resize(4 + length as usize, 0);
        file.read_exact(&mut bytes[4..])?;
        let header = size_prefixed_root_as_header(&bytes).map_err(|_| Damaged("the header cannot be read"))?;

        let count = header.features_count();
        let node_size = header.index_node_size();
        let index = 12 + u64::from(length);
        // A file holds at least one node of the index for each feature.
        if count > size / NODE || (count > 0 && node_size < 2) {
            return Err(Damaged("it has no index that fits its features"));
        }
        let index_bytes = match count {
            0 => 0,
            _ => PackedRTree::index_size(count as usize, node_size) as u64,
        };
        if index.saturating_add(index_bytes) > size {
            return Err(Damaged("the index is cut off"));
        }
        if header.columns().is_some_and(|columns| columns.len() > MOST_COLUMNS) {
            return Err(Damaged("it has too many columns"));
        }
        let columns = header.columns().into_iter().flatten();
        let columns = columns.map(|column| Column { kind: column.type_() });
        Ok(Self {
            columns: columns.collect(),
            geometry: header.geometry_type(),
            extent: header.envelope().and_then(|envelope| {
                let edges: Vec<f64> = envelope.iter().collect();
                edges.try_into().ok()
            }),
            count,
            node_size,
            index,
            data: index + index_bytes,
            file,
        })
    }

    /// How many shapes the file has.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Shapes in the order of the file, from `position` on.
    pub fn all(&mut self, position: u64, limit: usize) -> Result<Page, FeatureError> {
        let limit = limit.clamp(1, MOST_FEATURES);
        let end = self.count.min(position.saturating_add(limit as u64));
        let mut places = self.places(position.min(end)..end)?.into_iter().zip(position..);
        let next = (end < self.count).then_some(end);
        self.page(|_| Ok(places.next()), next, limit, None)
    }

    /// Shapes that meet the box, from `position` on, in the order of the file.
    pub fn in_box(&mut self, area: BoundingBox, position: u64, limit: usize) -> Result<Page, FeatureError> {
        let limit = limit.clamp(1, MOST_FEATURES);
        let [west, south, east, north] = area;
        // A box around everything needs no search, which would read the whole index.
        let covers = |[left, bottom, right, top]: BoundingBox| {
            west <= left && south <= bottom && east >= right && north >= top && west <= east
        };
        if self.count == 0 || self.extent.is_some_and(covers) {
            return self.all(position, limit);
        }
        // Across longitude 180, there is a part at each end.
        let mut parts: Vec<[f64; 2]> = if west <= east {
            vec![[west, east]]
        } else {
            vec![[west, 180.0], [-180.0, east]]
        };
        // Some files count longitudes on past 180, and the map draws those shapes on the other side.
        let [left, _, right, _] = self.extent.unwrap_or([-180.0, 0.0, 180.0, 0.0]);
        for turn in [(right > 180.0).then_some(360.0), (left < -180.0).then_some(-360.0)]
            .into_iter()
            .flatten()
        {
            let turned: Vec<[f64; 2]> = parts.iter().map(|&[west, east]| [west + turn, east + turn]).collect();
            parts.extend(turned);
        }
        let areas: Vec<[f64; 4]> = parts.iter().map(|&[west, east]| [west, south, east, north]).collect();
        let mut walk = Walk::new(self.count, self.node_size, self.index, &areas, position);
        self.page(|file| walk.next(file), None, limit, Some(&areas))
    }

    /// As `all` or `in_box`, but a page holds a shape unless there is none further on. Programs such as GDAL take an
    /// empty page for the last one.
    pub fn next_page(
        &mut self,
        area: Option<BoundingBox>,
        mut position: u64,
        limit: usize,
    ) -> Result<Page, FeatureError> {
        let (mut too_large, mut nowhere) = (0, 0);
        loop {
            let mut page = match area {
                Some(area) => self.in_box(area, position, limit)?,
                None => self.all(position, limit)?,
            };
            too_large += page.too_large;
            nowhere += page.nowhere;
            match page.next {
                Some(next) if page.features.is_empty() => position = next,
                _ => {
                    page.too_large = too_large;
                    page.nowhere = nowhere;
                    return Ok(page);
                }
            }
        }
    }

    /// The shape at one position. Nothing if there is none, or it is too large to give.
    pub fn at(&mut self, position: u64) -> Result<Option<Feature>, FeatureError> {
        if position >= self.count {
            return Ok(None);
        }
        let place = self.places(position..position + 1)?[0];
        match self.bytes_at(place, LARGEST_FEATURE)? {
            Some(bytes) => Ok(match feature::read(&bytes, &self.columns, self.geometry, None)? {
                ReadFeature::Found(feature) => Some(feature),
                ReadFeature::Outside | ReadFeature::Nowhere => None,
            }),
            None => Ok(None),
        }
    }

    /// The row of the feature at a place, without its shape.
    fn row_at(&mut self, place: u64) -> Result<u64, FeatureError> {
        // The list of rows names every shape, also one that is too large to be given.
        let bytes = self.bytes_at(place, u64::from(u32::MAX))?;
        feature::row(&bytes.ok_or(Damaged("a feature is cut off"))?, &self.columns)
    }

    /// Where the features at these positions are, as the last level of the index says.
    fn places(&mut self, positions: std::ops::Range<u64>) -> Result<Vec<u64>, FeatureError> {
        if positions.is_empty() {
            return Ok(Vec::new());
        }
        let nodes = (self.data - self.index) / NODE;
        let first = nodes - self.count + positions.start;
        self.file.seek(SeekFrom::Start(self.index + first * NODE))?;
        positions
            .map(|_| {
                let node = NodeItem::from_reader(&mut self.file).map_err(|_| Damaged("the index is cut off"))?;
                Ok(node.offset)
            })
            .collect()
    }

    /// The bytes of the feature that begins so far after the index, with their length in front. Nothing for one that
    /// is longer than `most`.
    fn bytes_at(&mut self, place: u64, most: u64) -> Result<Option<Vec<u8>>, FeatureError> {
        let cut_off = || Damaged("a feature is cut off");
        let start = self.data.checked_add(place).ok_or_else(cut_off)?;
        self.file.seek(SeekFrom::Start(start))?;
        let mut length = [0; 4];
        self.file.read_exact(&mut length).map_err(|_| cut_off())?;
        let length = u64::from(u32::from_le_bytes(length));
        if start.saturating_add(4 + length) > self.file.size() {
            return Err(cut_off());
        }
        if length > most {
            return Ok(None);
        }
        let mut bytes = (length as u32).to_le_bytes().to_vec();
        bytes.resize(4 + length as usize, 0);
        self.file.read_exact(&mut bytes[4..])?;
        Ok(Some(bytes))
    }

    /// Reads the features that `places` gives, each with its place and position, until the page is full. `after` is
    /// where the next page starts if the places run out first.
    fn page(
        &mut self,
        mut places: impl FnMut(&mut Cached<S>) -> Result<Option<(u64, u64)>, FeatureError>,
        after: Option<u64>,
        limit: usize,
        areas: Option<&[[f64; 4]]>,
    ) -> Result<Page, FeatureError> {
        let mut features = Vec::new();
        let (mut given, mut read, mut too_large, mut nowhere) = (0, 0, 0, 0);
        while let Some((place, position)) = places(&mut self.file)? {
            if features.len() == limit || given > MOST_PAGE_BYTES || read > MOST_READ_BYTES {
                return Ok(Page {
                    features,
                    too_large,
                    nowhere,
                    next: Some(position),
                });
            }
            let Some(bytes) = self.bytes_at(place, LARGEST_FEATURE)? else {
                too_large += 1;
                read += SKIPPED_BYTES;
                continue;
            };
            read += bytes.len() as u64;
            match feature::read(&bytes, &self.columns, self.geometry, areas)? {
                ReadFeature::Found(feature) => {
                    given += bytes.len() as u64;
                    features.push(feature);
                }
                ReadFeature::Outside => {}
                ReadFeature::Nowhere => nowhere += 1,
            }
        }
        Ok(Page {
            features,
            too_large,
            nowhere,
            next: after,
        })
    }
}
