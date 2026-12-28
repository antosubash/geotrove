//! Reads a source in blocks, so that the many small parts of a search become few requests.

use std::io::{self, Read, Seek, SeekFrom};

use bytes::Bytes;

use crate::Source;

const BLOCK: u64 = 256 << 10;
const MOST_BLOCKS: usize = 64;

pub struct Cached<S> {
    source: S,
    position: u64,
    /// The newest last.
    blocks: Vec<(u64, Bytes)>,
}

impl<S: Source> Cached<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            position: 0,
            blocks: Vec::new(),
        }
    }

    pub fn size(&self) -> u64 {
        self.source.size()
    }

    fn block(&mut self, number: u64) -> io::Result<Bytes> {
        if let Some(found) = self.blocks.iter().position(|(kept, _)| *kept == number) {
            let block = self.blocks.remove(found);
            self.blocks.push(block.clone());
            return Ok(block.1);
        }
        let start = number * BLOCK;
        let end = self.size().min(start + BLOCK);
        let bytes = self.source.read(start..end)?;
        if bytes.len() as u64 != end - start {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if self.blocks.len() == MOST_BLOCKS {
            self.blocks.remove(0);
        }
        self.blocks.push((number, bytes.clone()));
        Ok(bytes)
    }
}

impl<S: Source> Read for Cached<S> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.size() || buffer.is_empty() {
            return Ok(0);
        }
        let block = self.block(self.position / BLOCK)?;
        let from = (self.position % BLOCK) as usize;
        let length = buffer.len().min(block.len().saturating_sub(from));
        buffer[..length].copy_from_slice(&block[from..from + length]);
        self.position += length as u64;
        Ok(length)
    }
}

impl<S: Source> Seek for Cached<S> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(by) => self.position.checked_add_signed(by),
            SeekFrom::End(by) => self.size().checked_add_signed(by),
        };
        self.position = position.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}
