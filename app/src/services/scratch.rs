//! The disk that the app shares with the converter. Each attempt to convert a version has a folder of its own there,
//! `{version}/{attempt}/`; the build plan lists the files in it.

use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use laravel::config::Section;
use laravel::container::singleton;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{db, task};
use serde::de::DeserializeOwned;

use crate::config;

/// The converter's answers are far smaller, even for a file with thousands of columns.
const LARGEST_ANSWER: u64 = 16 * 1024 * 1024;

pub struct Scratch {
    config: config::scratch::Scratch,
}

/// One attempt to convert a version.
#[derive(Clone, Copy, Debug)]
pub struct Attempt {
    pub version_id: Uuid,
    pub id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Reserved,
    /// Other conversions have to end first.
    Short,
    /// The disk is smaller than that.
    TooSmall,
}

#[singleton]
async fn scratch(config: Section<config::scratch::Scratch>) -> laravel::Result<Scratch> {
    Ok(Scratch {
        config: (*config).clone(),
    })
}

impl Scratch {
    /// Sets aside `bytes` for an attempt, in place of what it had before.
    ///
    /// Reservations count, not files, because a conversion that has just started has written nothing yet.
    pub async fn reserve(&self, attempt: Attempt, bytes: i64) -> laravel::Result<Space> {
        let disk = rustix::fs::statvfs(&self.config.folder).map_err(io::Error::from)?;
        let size = disk.f_blocks.saturating_mul(disk.f_frsize);
        let size = size.min(self.config.max_bytes.unwrap_or(u64::MAX));
        let free = disk.f_bavail.saturating_mul(disk.f_frsize);
        let (size, free) = (saturated(size), saturated(free));
        if bytes > size {
            return Ok(Space::TooSmall);
        }

        let Attempt { version_id, id } = attempt;
        let now: Timestamp = laravel::now().into();
        db::transaction(async |_| {
            // One at a time, so that two attempts cannot count on the same space.
            db::query!("LOCK TABLE scratch_reservations IN EXCLUSIVE MODE")
                .statement()
                .await?;
            let others =
                db::query!("SELECT coalesce(sum(bytes), 0)::bigint FROM scratch_reservations WHERE attempt <> {id}")
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
            let before = db::query!("SELECT bytes FROM scratch_reservations WHERE attempt = {id}")
                .scalar::<i64>()
                .await?
                .unwrap_or(0);
            // Other programs may use the disk too, and nobody reserves space for them.
            if others.saturating_add(bytes) > size || bytes - before > free {
                return Ok(Space::Short);
            }

            db::query!(
                "INSERT INTO scratch_reservations (attempt, version_id, bytes, created_at)
                 VALUES ({id}, {version_id}, {bytes}, {now})
                 ON CONFLICT (attempt) DO UPDATE SET bytes = excluded.bytes"
            )
            .insert()
            .await?;
            Ok(Space::Reserved)
        })
        .await
    }

    /// Whether nobody has ended the attempt, as another worker does that takes the job over.
    pub async fn is_current(&self, attempt: Attempt) -> laravel::Result<bool> {
        let id = attempt.id;
        let found = db::query!("SELECT 1::bigint FROM scratch_reservations WHERE attempt = {id}")
            .scalar::<i64>()
            .await?;

        Ok(found.is_some())
    }

    pub fn folder(&self, attempt: Attempt) -> PathBuf {
        self.config
            .folder
            .join(attempt.version_id.to_string())
            .join(attempt.id.to_string())
    }

    /// Writes a file that the converter never sees half written.
    pub fn write(&self, attempt: Attempt, name: &str, content: &str) -> io::Result<()> {
        let folder = self.folder(attempt);
        let unfinished = folder.join(format!("{name}.new"));
        fs::write(&unfinished, content)?;
        fs::rename(unfinished, folder.join(name))
    }

    pub fn has(&self, attempt: Attempt, name: &str) -> bool {
        self.folder(attempt).join(name).exists()
    }

    /// Reads an answer of the converter, or `None` when it has not written it.
    pub fn read<T: DeserializeOwned>(&self, attempt: Attempt, name: &str) -> laravel::Result<Option<T>> {
        let path = self.folder(attempt).join(name);
        let about = match fs::metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            about => about?,
        };
        if about.len() > LARGEST_ANSWER {
            return Err(laravel::Error::msg(format!("the converter's {name} is too large")));
        }

        Ok(Some(serde_json::from_slice(&fs::read(path)?)?))
    }

    /// Waits until the converter has written one of these files. Returns false when that takes until `end`.
    pub async fn wait_for(&self, attempt: Attempt, names: &[&str], end: Timestamp) -> bool {
        loop {
            if names.iter().any(|name| self.has(attempt, name)) {
                return true;
            }
            if laravel::now().timestamp() >= end {
                return false;
            }
            task::sleep(1.seconds()).await;
        }
    }

    /// Stops an attempt and removes all that it has on the disk. Returns false if the converter does not answer, and
    /// then keeps everything, because a job may still be writing there.
    pub async fn end(&self, attempt: Attempt) -> laravel::Result<bool> {
        let folder = self.folder(attempt);
        if folder.exists() {
            if !self.has(attempt, "stopped") {
                self.write(attempt, "cancel", "")?;
                if !self
                    .wait_for(attempt, &["stopped"], laravel::now().plus(5.minutes()).into())
                    .await
                {
                    return Ok(false);
                }
            }
            task::spawn_blocking(move || {
                remove(&folder)?;
                // Fails while it holds another attempt.
                folder.parent().map(fs::remove_dir);
                io::Result::Ok(())
            })
            .await??;
        }

        let id = attempt.id;
        db::query!("DELETE FROM scratch_reservations WHERE attempt = {id}")
            .delete()
            .await?;

        Ok(true)
    }

    /// Ends all attempts of a version, such as those of a worker that was killed.
    pub async fn end_all(&self, version_id: Uuid) -> laravel::Result<bool> {
        for id in folders_in(&self.config.folder.join(version_id.to_string()))? {
            if !self.end(Attempt { version_id, id }).await? {
                return Ok(false);
            }
        }
        // Those that ended before they had a folder.
        db::query!("DELETE FROM scratch_reservations WHERE version_id = {version_id}")
            .delete()
            .await?;

        Ok(true)
    }

    /// The versions that have a folder or a reservation.
    pub async fn versions(&self) -> laravel::Result<Vec<Uuid>> {
        let mut versions = folders_in(&self.config.folder)?;
        let reserved = db::query!("SELECT DISTINCT version_id FROM scratch_reservations")
            .select()
            .await?;
        for row in reserved {
            versions.push(row.try_get("version_id")?);
        }
        versions.sort_unstable();
        versions.dedup();

        Ok(versions)
    }
}

fn saturated(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

/// The folders that carry an id as their name. A folder that does not exist has none.
fn folders_in(folder: &Path) -> io::Result<Vec<Uuid>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir()
            && let Some(Ok(id)) = entry.file_name().to_str().map(str::parse)
        {
            ids.push(id);
        }
    }

    Ok(ids)
}

/// Removes a folder with everything in it.
///
/// A hostile file may have made the converter leave folders nested without end, or closed ones. The standard library
/// calls itself for each level and runs out of memory for that. So this moves each folder up to the top first.
fn remove(top: &Path) -> io::Result<()> {
    let mut moved = 0_u64;
    let mut left = vec![top.to_owned()];
    while let Some(folder) = left.last().cloned() {
        let before = left.len();
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                // Without this, a folder that its owner closed can be neither moved nor read.
                fs::set_permissions(entry.path(), Permissions::from_mode(0o700))?;
                if folder == top {
                    left.push(entry.path());
                } else {
                    moved += 1;
                    let path = top.join(format!("removed-{moved}"));
                    fs::rename(entry.path(), &path)?;
                    left.push(path);
                }
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        if left.len() == before {
            match fs::remove_dir(&folder) {
                // The converter has just written another `stopped`.
                Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {}
                result => {
                    result?;
                    left.pop();
                }
            }
        }
    }

    Ok(())
}
