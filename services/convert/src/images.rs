//! Makes clean copies of the photos in an archive.

use std::time::Duration;
use std::{fs, io};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::job::{Failure, Tools};
use crate::reader::photos::{COPIES, Contents, Copied, FOLDER, ORIGINAL, Unpacked};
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
        return Err(Failure::refused(
            "This archive holds no JPEG photos. Zip the photos themselves, as .jpg files, and upload that zip",
        ));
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
                // Made here, because an answer from the sandbox could lead elsewhere.
                let folder = format!("{FOLDER}/{}", stored.number);
                let outcome = clean(tools, &folder)?;
                (Some(folder), Some(stored.checksum), outcome)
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
    check_files(tools, &photos)?;
    Ok(Meta {
        photos,
        duplicates,
        skipped,
    })
}

fn check_files(tools: &Tools, photos: &[Photo]) -> io::Result<()> {
    check_folders(
        tools,
        photos.iter().filter_map(|photo| {
            let has_copies = matches!(photo.outcome, Outcome::Copied(_));
            Some(Expected {
                folder: photo.folder.as_deref()?,
                has_original: true,
                has_copies,
            })
        }),
    )
}

/// The files that the folder of a photo should hold.
pub struct Expected<'a> {
    pub folder: &'a str,
    pub has_original: bool,
    pub has_copies: bool,
}

/// Makes sure that these files are there.
///
/// Only once the last sandbox has ended, because each could put a link in the place of any file or folder in `work/`,
/// also of another photo.
pub fn check_folders<'a>(tools: &Tools, folders: impl Iterator<Item = Expected<'a>>) -> io::Result<()> {
    let is_folder = |name: &str| Ok::<_, io::Error>(fs::symlink_metadata(tools.work().join(name))?.is_dir());
    let mut is_plain = is_folder(FOLDER)?;
    for Expected {
        folder,
        has_original,
        has_copies,
    } in folders
    {
        is_plain &= is_folder(folder)?;
        if has_original {
            is_plain &= tools.has_output(&format!("{folder}/{ORIGINAL}"))?;
        }
        if has_copies {
            for (copy, ..) in COPIES {
                is_plain &= tools.has_output(&format!("{folder}/{copy}.jpg"))?;
            }
        }
    }
    if is_plain {
        Ok(())
    } else {
        Err(io::Error::other("a photo is not a plain file"))
    }
}

fn clean(tools: &Tools, folder: &str) -> Result<Outcome, Failure> {
    Ok(match read_one(tools, &[CLEAN_PHOTO, folder])? {
        Ok(copied) => Outcome::Copied(copied),
        Err(reason) => Outcome::Failed { reason },
    })
}

/// Runs a reader on one photo. The inner error says why this photo cannot be used.
///
/// Each photo has a sandbox of its own, so that one which crashes or stalls the reader does not stop the others.
pub fn read_one<T: DeserializeOwned>(tools: &Tools, args: &[&str]) -> Result<Result<T, String>, Failure> {
    let unreadable = || Failure::refused("This photo is damaged");
    read_one_within(tools, TIME_PER_PHOTO, unreadable, args)
}

/// `crashed` is the answer about a photo at which the reader crashes.
pub fn read_one_within<T: DeserializeOwned>(
    tools: &Tools,
    limit: Duration,
    crashed: impl FnOnce() -> Failure,
    args: &[&str],
) -> Result<Result<T, String>, Failure> {
    match tools.within(limit, || tools.read_or(crashed, args)) {
        Ok(found) => Ok(Ok(found)),
        // The whole job has run out of time, not this photo.
        Err(failure) if tools.is_out_of_time() => Err(failure),
        Err(Failure::Refused(reason)) => Ok(Err(reason)),
        Err(failure) => Err(failure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_a_later_sandbox_leaves_is_noticed() {
        let photo = |folder: &str| Photo {
            name: "a.jpg".to_owned(),
            folder: Some(folder.to_owned()),
            checksum: None,
            outcome: Outcome::Copied(Copied {
                width: 1,
                height: 1,
                taken_at: None,
                position: None,
                direction: None,
            }),
        };
        let make = "mkdir -p photos/0; for name in original full medium small; do echo > photos/0/$name.jpg; done;";
        let cases = [
            (":", true),
            ("ln -sf /etc/passwd photos/0/full.jpg", false),
            ("ln -sf /etc/passwd photos/0/original.jpg", false),
            ("mv photos/0 other; ln -s ../other photos/0", false),
            ("mv photos other; ln -s other photos", false),
        ];
        for (trick, is_fine) in cases {
            let folder = tempfile::tempdir().unwrap();
            let tools = Tools::for_test(folder.path(), 1_000_000);
            let script = format!("{make} {trick}");
            assert!(
                tools
                    .run("bash", &["-c", &script])
                    .is_ok_and(|finished| finished.code == 0)
            );
            assert_eq!(check_files(&tools, &[photo("photos/0")]).is_ok(), is_fine, "{trick}");
        }
    }
}
