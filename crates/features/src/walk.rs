//! Walks the index for the shapes whose boxes meet an area, one after another in the order of the file. So a page reads
//! only as far into the index as it gets, however many shapes meet the area.
//!
//! The index is a packed R-tree: the root comes first and the boxes of the shapes last, and the node `n` of one level
//! holds the nodes from `n` times the size of a node on, of the level below.

use std::io::{Read, Seek, SeekFrom};

use flatgeobuf::packed_r_tree::NodeItem;

use crate::{Damaged, FeatureError, NODE};

pub(crate) struct Walk {
    /// Where each level begins and how many nodes it has, the shapes first.
    levels: Vec<(u64, u64)>,
    node_size: u64,
    /// Where the index begins in the file.
    index: u64,
    areas: Vec<[f64; 4]>,
    /// The shapes before this one are passed over.
    from: u64,
    /// The nodes that meet an area and are still to be looked into, the next one last: the level, the number of the
    /// node in it, and its place.
    open: Vec<(usize, u64, u64)>,
}

impl Walk {
    /// For an index of `count` shapes, of which there is at least one.
    pub(crate) fn new(count: u64, node_size: u16, index: u64, areas: &[[f64; 4]], from: u64) -> Self {
        let node_size = u64::from(node_size.max(2));
        let mut sizes = vec![count];
        let mut size = count;
        loop {
            size = size.div_ceil(node_size);
            sizes.push(size);
            if size <= 1 {
                break;
            }
        }
        let mut end: u64 = sizes.iter().sum();
        let levels = sizes
            .into_iter()
            .map(|size| {
                end -= size;
                (end, size)
            })
            .collect::<Vec<_>>();
        let root = (levels.len() - 1, 0, 0);
        Self {
            levels,
            node_size,
            index,
            areas: areas.to_vec(),
            from,
            open: vec![root],
        }
    }

    /// The place and the position of the next shape whose box meets an area.
    pub(crate) fn next(&mut self, file: &mut (impl Read + Seek)) -> Result<Option<(u64, u64)>, FeatureError> {
        while let Some((level, number, place)) = self.open.pop() {
            if level == 0 {
                return Ok(Some((place, number)));
            }
            let (start, size) = self.levels[level - 1];
            let first = number * self.node_size;
            let end = size.min(first + self.node_size);
            // How many shapes a node of the level below holds.
            let holds = self.node_size.saturating_pow(level as u32 - 1);
            let first_wanted = first.max(self.from / holds);
            if first_wanted >= end {
                continue;
            }
            file.seek(SeekFrom::Start(self.index + (start + first_wanted) * NODE))?;
            let found = self.open.len();
            for child in first_wanted..end {
                let node = NodeItem::from_reader(&mut *file).map_err(|_| Damaged("the index is cut off"))?;
                if self.meets(&node) {
                    self.open.push((level - 1, child, node.offset));
                }
            }
            self.open[found..].reverse();
        }
        Ok(None)
    }

    fn meets(&self, node: &NodeItem) -> bool {
        self.areas.iter().any(|&[west, south, east, north]| {
            node.max_x >= west && node.max_y >= south && node.min_x <= east && node.min_y <= north
        })
    }
}
