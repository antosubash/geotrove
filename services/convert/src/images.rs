//! Makes clean copies of the photos in an archive.

use std::time::Duration;

use serde::Serialize;

use crate::job::{Failure, Tools};
use crate::reader::photos::{COPIES, Contents, Copied, FOLDER, Unpacked};
use crate::reader::{CLEAN_PHOTO, LIST_PHOTOS, UNPACK_PHOTOS};

const SOURCE: &str = "/source/source.zip";

/// More would be a collection that needs another way in than one archive.
const MOST_PHOTOS: usize = 2000;

/// Photos are compressed already. So an archive that claims to grow to more than twice its size, apart
/// from some small files, was made to fill the disk.
const MOST_EXPANSION: u64 = 2;
const SMALL_ARCHIVE: u64 = 16 * 1024 * 1024;

/// A photo of 100 megapixels takes a few seconds. One can be made to take hours.
const TIME_PER_PHOTO: Duration = Duration::from_mins(2);

#[derive(Serialize)]
pub struct Meta {
    photos: Vec<Photo>,
    /// How many photos were left out because the archive holds the same file already.
    duplicates: usize,
    /// How many files are not photos by their name.
    skipped: usize,
}

#[derive(Serialize)]
struct Photo {
    /// Its name in the archive, without folders.
    name: String,
    /// The folder in `work/` with the original and, if it could be read, the copies.
    folder: Option<String>,
    /// SHA-256 of the original.
    checksum: Option<String>,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Outcome {
    Copied(Copied),
    Failed { reason: String },
}

fn damaged() -> Failure {
    Failure::refused("This file is damaged or is not a zip archive")
}

/// Guesses how many bytes the photos and their copies take, twice of which is set aside. A copy of a
/// strongly compressed photo can be several times as large as the photo.
pub fn plan(tools: &Tools) -> Result<u64, Failure> {
    let contents: Contents = tools.read_or(damaged, &[LIST_PHOTOS, SOURCE])?;
    if contents.photos == 0 {
        return Err(Failure::refused("This archive holds no JPEG photos"));
    }
    if contents.photos > MOST_PHOTOS {
        return Err(Failure::refused(format!(
            "This archive holds more than {MOST_PHOTOS} photos"
        )));
    }
    if contents.bytes
        > contents
            .archive_bytes
            .saturating_mul(MOST_EXPANSION)
            .saturating_add(SMALL_ARCHIVE)
    {
        return Err(Failure::refused("This archive grows too large when it is unpacked"));
    }
    Ok(contents.bytes.saturating_mul(3))
}

pub fn convert(tools: &Tools) -> Result<Meta, Failure> {
    let Unpacked {
        photos: unpacked,
        duplicates,
        skipped,
    } = tools.read_or(damaged, &[UNPACK_PHOTOS, SOURCE, FOLDER])?;

    let mut photos = Vec::new();
    for photo in unpacked {
        let (folder, checksum, outcome) = match photo.stored {
            Ok(stored) => {
                let outcome = clean(tools, &stored.folder)?;
                (Some(stored.folder), Some(stored.checksum), outcome)
            }
            Err(reason) => (None, None, Outcome::Failed { reason }),
        };
        photos.push(Photo {
            name: photo.name,
            folder,
            checksum,
            outcome,
        });
    }
    Ok(Meta {
        photos,
        duplicates,
        skipped,
    })
}

/// Each photo has a sandbox of its own, so that one which crashes or stalls the reader does not stop
/// the others.
fn clean(tools: &Tools, folder: &str) -> Result<Outcome, Failure> {
    let unreadable = || Failure::refused("This photo is damaged");
    let copied = tools.within(TIME_PER_PHOTO, || tools.read_or(unreadable, &[CLEAN_PHOTO, folder]));
    match copied {
        Ok(copied) => {
            for name in COPIES.map(|(name, ..)| name) {
                if !tools.has_output(&format!("{folder}/{name}.jpg"))? {
                    return Err(std::io::Error::other("a copy is not a plain file").into());
                }
            }
            Ok(Outcome::Copied(copied))
        }
        // The whole job has run out of time, not this photo.
        Err(failure) if tools.is_out_of_time() => Err(failure),
        Err(Failure::Refused(reason)) => Ok(Outcome::Failed { reason }),
        Err(failure) => Err(failure),
    }
}
