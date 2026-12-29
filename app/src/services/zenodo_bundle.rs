//! A record of Zenodo may list the files of a shapefile one by one. The import then zips them,
//! because an original is one file.

use std::io::{self, Write};
use std::mem;
use std::pin::pin;

use laravel::axum::body::{Body, Bytes};
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::task;
use tokio::sync::mpsc;
use zip::ZipWriter;
use zip::result::ZipResult;
use zip::write::SimpleFileOptions;

use crate::services::imports;
use crate::services::large_files::{LargeFiles, PART_SIZE};
use crate::services::zenodo::File;

/// Without these, there is nothing to draw.
const NEEDED: [&str; 2] = ["shx", "dbf"];
/// Every file that goes into the archive with the `.shp` file.
const BESIDE: [&str; 4] = ["shx", "dbf", "prj", "cpg"];

pub struct Shapefile<'a> {
    pub shp: &'a File,
    pub beside: Vec<&'a File>,
}

impl<'a> Shapefile<'a> {
    /// The shapefile whose `.shp` file this is, if the record has its other files too.
    pub fn of(shp: &'a File, files: &'a [File]) -> Option<Self> {
        let (stem, ending) = split(&shp.name)?;
        if ending != "shp" {
            return None;
        }
        let part = |wanted: &str| {
            let of_ending = || {
                files.iter().filter_map(|file| {
                    let (other, ending) = split(&file.name)?;
                    (ending == wanted).then_some((other, file))
                })
            };
            if let Some((_, file)) = of_ending().find(|(other, _)| *other == stem) {
                return Some(file);
            }
            // Another case only if there is no doubt, and it is not the part of a `.shp` file of its own.
            let mut alike = of_ending().filter(|(other, _)| {
                other.eq_ignore_ascii_case(stem)
                    && !files
                        .iter()
                        .any(|file| split(&file.name).is_some_and(|(stem, ending)| ending == "shp" && stem == *other))
            });
            let (_, file) = alike.next()?;
            alike.next().is_none().then_some(file)
        };
        NEEDED.iter().all(|ending| part(ending).is_some()).then(|| Self {
            shp,
            beside: BESIDE.iter().filter_map(|ending| part(ending)).collect(),
        })
    }

    /// The name of the archive.
    pub fn name(&self) -> String {
        format!("{}.zip", split(&self.shp.name).map_or("", |(stem, _)| stem))
    }

    pub fn files(&self) -> impl Iterator<Item = &'a File> {
        [self.shp].into_iter().chain(self.beside.clone())
    }

    pub fn size(&self) -> i64 {
        self.files().fold(0, |sum, file| sum.saturating_add(file.size))
    }
}

/// The name of a file without its ending, and the ending in lower case.
fn split(name: &str) -> Option<(&str, String)> {
    let (stem, ending) = name.rsplit_once('.')?;
    Some((stem, ending.to_ascii_lowercase()))
}

/// Where a file of the shapefile waits until all of them are zipped.
pub fn part_key(version_id: Uuid, name: &str) -> String {
    format!(
        "originals/{version_id}/part.{}",
        split(name).map_or_else(String::new, |(_, ending)| ending)
    )
}

/// The name in the archive. GDAL finds the files beside a `.shp` file only under exactly its name.
fn entry(shp: &str, name: &str) -> String {
    let base = shp.rsplit('/').next().unwrap_or(shp);
    format!(
        "{}.{}",
        split(base).map_or(base, |(stem, _)| stem),
        split(name).map_or_else(String::new, |(_, ending)| ending)
    )
}

enum Piece {
    Start(String),
    Bytes(Bytes),
}

/// Zips the stored parts into the file at `key`, without a copy on the local disk. The `.shp` file is the first
/// part. Returns false if the import of the version has ended in the meantime.
///
/// Holds about three parts of an upload in memory, whatever the size of the files.
pub async fn zip(files: &LargeFiles, version_id: Uuid, key: &str, parts: &[File]) -> laravel::Result<bool> {
    zip_in_chunks(files, version_id, key, parts, PART_SIZE).await
}

/// `zip` with the size of a part of the upload, which tests make small.
pub async fn zip_in_chunks(
    files: &LargeFiles,
    version_id: Uuid,
    key: &str,
    parts: &[File],
    part_size: u64,
) -> laravel::Result<bool> {
    files.abort_unfinished(key).await?;
    let upload_id = files.start(key).await?;

    let zipped = zip_into(files, version_id, key, &upload_id, parts, part_size).await;
    if !matches!(zipped, Ok(true))
        && let Err(error) = files.abort(key, &upload_id).await
    {
        laravel::report(error);
    }

    zipped
}

async fn zip_into(
    files: &LargeFiles,
    version_id: Uuid,
    key: &str,
    upload_id: &str,
    parts: &[File],
    part_size: u64,
) -> laravel::Result<bool> {
    let Some(shp) = parts.first() else {
        return Err(laravel::Error::msg("an import without parts to zip"));
    };
    let part_size = usize::try_from(part_size)?;
    let (pieces, received) = mpsc::channel(4);
    let (chunks, mut made) = mpsc::channel::<Vec<u8>>(1);
    let writer = task::spawn_blocking(move || write(received, Chunks::new(chunks, part_size)));
    let feed = async move {
        for file in parts {
            // A send fails only once the writer has, and it says why below.
            if pieces.send(Piece::Start(entry(&shp.name, &file.name))).await.is_err() {
                break;
            }
            let key = part_key(version_id, &file.name);
            let mut stored = pin!(files.read_whole(&key, file.size.unsigned_abs()));
            while let Some(chunk) = stored.next().await {
                if pieces.send(Piece::Bytes(chunk?)).await.is_err() {
                    return Ok(());
                }
            }
        }
        Ok::<_, laravel::Error>(())
    };
    // Owns the receiver: once it stops, the writer and the feed must fail too, and not wait for it.
    let store = async move {
        let mut number = 0;
        while let Some(chunk) = made.recv().await {
            number += 1;
            if !imports::is_importing(version_id).await? {
                return Ok(false);
            }
            let size = chunk.len() as u64;
            if !files
                .store_part(key, upload_id, number, size, Body::from(chunk))
                .await?
            {
                return Err(laravel::Error::msg("another worker has ended the upload of an archive"));
            }
        }
        Ok(true)
    };
    let ((), is_wanted) = tokio::try_join!(feed, store)?;
    if !is_wanted {
        return Ok(false);
    }
    writer.await??;

    // Nobody else completes this upload, so without parts another worker has ended it.
    let stored = files.parts(key, upload_id).await?.unwrap_or_default();
    if stored.is_empty() {
        return Err(laravel::Error::msg("another worker has ended the upload of an archive"));
    }
    files.complete(key, upload_id, &stored).await?;

    Ok(true)
}

fn write(mut pieces: mpsc::Receiver<Piece>, chunks: Chunks) -> ZipResult<()> {
    let options = SimpleFileOptions::default().large_file(true);
    let mut archive = ZipWriter::new_stream(chunks);
    while let Some(piece) = pieces.blocking_recv() {
        match piece {
            Piece::Start(name) => archive.start_file(name, options)?,
            Piece::Bytes(bytes) => archive.write_all(&bytes)?,
        }
    }
    archive.finish()?.into_inner().send_rest()?;

    Ok(())
}

/// What the archive is written into: it sends on each full part of an upload.
struct Chunks {
    size: usize,
    buffer: Vec<u8>,
    made: mpsc::Sender<Vec<u8>>,
}

impl Chunks {
    fn new(made: mpsc::Sender<Vec<u8>>, size: usize) -> Self {
        Self {
            size,
            buffer: Vec::new(),
            made,
        }
    }

    fn send(&self, chunk: Vec<u8>) -> io::Result<()> {
        self.made
            .blocking_send(chunk)
            .map_err(|_| io::Error::other("nothing takes the archive any more"))
    }

    fn send_rest(mut self) -> io::Result<()> {
        let rest = mem::take(&mut self.buffer);
        self.send(rest)
    }
}

impl Write for Chunks {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        while self.buffer.len() >= self.size {
            let rest = self.buffer.split_off(self.size);
            let full = mem::replace(&mut self.buffer, rest);
            self.send(full)?;
        }

        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
