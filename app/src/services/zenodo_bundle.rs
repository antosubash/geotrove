//! A record of Zenodo may list the files of a shapefile one by one. The import then zips them,
//! because an original is one file.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use laravel::axum::body::Bytes;
use laravel::lang;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::task;
use md5::{Digest, Md5};
use tokio::sync::mpsc;
use zip::ZipWriter;
use zip::result::ZipResult;
use zip::write::SimpleFileOptions;

use crate::services::zenodo::{File, Trouble, Zenodo};
use crate::services::{hex, imports};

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
            files.iter().find(|file| {
                split(&file.name).is_some_and(|(other, ending)| ending == wanted && other.eq_ignore_ascii_case(stem))
            })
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

enum Piece {
    Start(String),
    Bytes(Bytes),
}

/// Fetches the files into a zip archive at `path`. Returns false if the import of the version has ended in the
/// meantime.
pub async fn fetch(
    zenodo: &Zenodo,
    record_id: i64,
    shapefile: &Shapefile<'_>,
    path: PathBuf,
    version_id: Uuid,
) -> laravel::Result<bool> {
    let (pieces, received) = mpsc::channel(4);
    let writer = task::spawn_blocking(move || write(path, received));

    for file in shapefile.files() {
        if !imports::is_importing(version_id).await? {
            return Ok(false);
        }
        let name = &file.name;
        let mut incoming = zenodo.file(record_id, name, 0).await?;
        let entry = name.rsplit('/').next().unwrap_or(name).to_owned();
        // A send fails only once the writer has, and it says why below.
        if pieces.send(Piece::Start(entry)).await.is_err() {
            break;
        }
        let (mut hash, mut size) = (Md5::new(), 0_u64);
        while let Some(chunk) = incoming.next().await {
            let chunk =
                chunk.map_err(|_| Trouble::Passing(lang::get!("The download from Zenodo keeps breaking off.")))?;
            size = size.saturating_add(chunk.len() as u64);
            if size > file.size.unsigned_abs() {
                return Err(Trouble::Refused(format!("{name} is larger than Zenodo says.")).into());
            }
            hash.update(&chunk);
            if pieces.send(Piece::Bytes(chunk)).await.is_err() {
                break;
            }
        }
        if size != file.size.unsigned_abs() || hex(hash.finalize()) != file.checksum {
            return Err(Trouble::Refused(format!(
                "{name} arrived damaged: its checksum is not the one on Zenodo."
            ))
            .into());
        }
    }

    drop(pieces);
    writer.await??;

    Ok(true)
}

fn write(path: PathBuf, mut pieces: mpsc::Receiver<Piece>) -> ZipResult<()> {
    let options = SimpleFileOptions::default().large_file(true);
    let mut archive = ZipWriter::new(fs::File::create(path)?);
    while let Some(piece) = pieces.blocking_recv() {
        match piece {
            Piece::Start(name) => archive.start_file(name, options)?,
            Piece::Bytes(bytes) => archive.write_all(&bytes)?,
        }
    }
    archive.finish()?;

    Ok(())
}
