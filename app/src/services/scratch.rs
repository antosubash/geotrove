//! The disk that the app shares with the converter. Each attempt to convert a version has a folder of its own there,
//! `{version}/{attempt}/`; the build plan lists the files in it.

use std::fs::{self, Permissions};
use std::io;
use std::num::NonZeroU64;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use laravel::config::Section;
use laravel::container::singleton;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{db, feature, task};
use serde::de::DeserializeOwned;

use crate::{config, settings};

/// The converter's answers are far smaller, even for a file with thousands of columns.
const LARGEST_ANSWER: u64 = 16 * 1024 * 1024;

pub struct Scratch {
    config: config::scratch::Scratch,
}

/// One attempt to convert a version, or to cover some of its photos.
#[derive(Clone, Copy, Debug)]
pub struct Attempt {
    pub version_id: Uuid,
    pub id: Uuid,
}

impl Attempt {
    /// A new one.
    pub fn of(version_id: Uuid) -> Self {
        Self {
            version_id,
            id: laravel::str::uuid7(),
        }
    }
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
    /// Sets aside `bytes` for a new attempt.
    ///
    /// Reservations count, not files, because a conversion that has just started has written nothing yet.
    pub async fn reserve(&self, attempt: Attempt, bytes: i64) -> laravel::Result<Space> {
        let Attempt { version_id, id } = attempt;
        let now: Timestamp = laravel::now().into();
        self.reserve_with(attempt, bytes, async || {
            db::query!(
                "INSERT INTO scratch_reservations (attempt, version_id, bytes, created_at)
                 VALUES ({id}, {version_id}, {bytes}, {now})"
            )
            .insert()
            .await?;
            Ok(())
        })
        .await
    }

    /// Sets aside `bytes`, unless the attempt has more already, which others must not get meanwhile.
    pub async fn reserve_at_least(&self, attempt: Attempt, bytes: i64) -> laravel::Result<Space> {
        let id = attempt.id;
        let before = db::query!("SELECT bytes FROM scratch_reservations WHERE attempt = {id}")
            .scalar::<i64>()
            .await?;

        self.reserve_more(attempt, bytes.max(before.unwrap_or(0))).await
    }

    /// Sets aside `bytes` in place of what the attempt had before.
    pub async fn reserve_more(&self, attempt: Attempt, bytes: i64) -> laravel::Result<Space> {
        let id = attempt.id;
        self.reserve_with(attempt, bytes, async || {
            let updated = db::query!("UPDATE scratch_reservations SET bytes = {bytes} WHERE attempt = {id}")
                .update()
                .await?;
            // A new row would bring back an attempt that another worker has ended.
            if updated == 0 {
                return Err(laravel::Error::msg("the attempt has been ended"));
            }
            Ok(())
        })
        .await
    }

    async fn reserve_with(
        &self,
        attempt: Attempt,
        bytes: i64,
        save: impl AsyncFnOnce() -> laravel::Result<()>,
    ) -> laravel::Result<Space> {
        let id = attempt.id;
        let most = feature::value(settings::conversion_space)
            .await?
            .map_or(u64::MAX, NonZeroU64::get);
        db::transaction(async |_| {
            // One at a time, so that two attempts cannot count on the same space.
            db::query!("LOCK TABLE scratch_reservations IN EXCLUSIVE MODE")
                .statement()
                .await?;
            let sum = db::query!(
                "SELECT coalesce(sum(bytes) FILTER (WHERE attempt <> {id}), 0)::bigint AS others,
                        coalesce(sum(bytes) FILTER (WHERE attempt = {id}), 0)::bigint AS before
                 FROM scratch_reservations"
            )
            .select_one()
            .await?
            .ok_or_else(|| laravel::Error::msg("a sum has no row"))?;
            let (others, before) = (sum.try_get("others")?, sum.try_get("before")?);

            let space = self.disk(most)?.space_for(bytes, before, others);
            if space == Space::Reserved {
                save().await?;
            }
            Ok(space)
        })
        .await
    }

    /// How much of the disk that holds the folder is free, in percent. With Docker's volumes in their usual place, that
    /// disk also holds the database and the stored files.
    pub fn free_percent(&self) -> io::Result<i64> {
        let disk = self.disk(u64::MAX)?;
        Ok(disk.free.saturating_mul(100) / disk.size.max(1))
    }

    fn disk(&self, most: u64) -> io::Result<Disk> {
        let disk = rustix::fs::statvfs(&self.config.folder)?;
        let size = disk.f_blocks.saturating_mul(disk.f_frsize);
        Ok(Disk {
            size: saturated(size.min(most)),
            free: saturated(disk.f_bavail.saturating_mul(disk.f_frsize)),
        })
    }

    /// Whether nobody else has ended the attempt or is about to, as another worker does that takes the job over.
    pub async fn is_current(&self, attempt: Attempt) -> laravel::Result<bool> {
        if self.has(attempt, "cancel") {
            return Ok(false);
        }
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

    /// Waits until the converter has written one of these files, or another worker has removed the attempt. Returns
    /// false when that takes until `end`.
    pub async fn wait_for(&self, attempt: Attempt, names: &[&str], end: Timestamp) -> bool {
        loop {
            if names.iter().any(|name| self.has(attempt, name)) || !self.folder(attempt).exists() {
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
                ignore_missing(self.write(attempt, "cancel", ""))?;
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

/// In bytes.
struct Disk {
    size: i64,
    free: i64,
}

impl Disk {
    /// `before` is what the attempt has already, and `others` what all other attempts have.
    fn space_for(&self, bytes: i64, before: i64, others: i64) -> Space {
        if bytes > self.size {
            return Space::TooSmall;
        }
        if bytes <= before {
            return Space::Reserved;
        }
        // Other programs may use the disk too. The others may have written part of theirs, which then counts twice. But
        // waiting too long does less harm than a full disk.
        let is_free = others.saturating_add(bytes - before) <= self.free;
        if is_free && others.saturating_add(bytes) <= self.size {
            Space::Reserved
        } else {
            Space::Short
        }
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

/// Two workers may remove the same folder at once.
fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Removes a folder with everything in it. It may be stopped at any point and run again.
///
/// A hostile file may have made the converter leave folders nested without end, or closed ones. The standard library
/// calls itself for each level and runs out of memory for that. So this moves each folder up to the top first.
fn remove(top: &Path) -> io::Result<()> {
    let mut left = vec![top.to_owned()];
    while let Some(folder) = left.last().cloned() {
        let entries = match fs::read_dir(&folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                left.pop();
                continue;
            }
            entries => entries?,
        };
        let before = left.len();
        for entry in entries {
            let entry = entry?;
            let is_folder = match entry.file_type() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                kind => kind?.is_dir(),
            };
            if !is_folder {
                ignore_missing(fs::remove_file(entry.path()))?;
                continue;
            }
            // Without this, a folder that its owner closed can be neither moved nor read.
            ignore_missing(fs::set_permissions(entry.path(), Permissions::from_mode(0o700)))?;
            if folder == top {
                left.push(entry.path());
            } else {
                // A name that no other run uses.
                let path = top.join(format!("removed-{}", laravel::str::uuid7()));
                ignore_missing(fs::rename(entry.path(), &path))?;
                left.push(path);
            }
        }
        if left.len() == before {
            match fs::remove_dir(&folder) {
                // Something was added in the meantime, such as another `stopped` from the converter.
                Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {}
                result => {
                    ignore_missing(result)?;
                    left.pop();
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_that_others_have_reserved_is_not_free() {
        // Other programs use 60 of 100 bytes.
        let disk = Disk { size: 100, free: 40 };
        assert_eq!(disk.space_for(30, 0, 0), Space::Reserved);
        assert_eq!(disk.space_for(30, 0, 30), Space::Short);
        assert_eq!(disk.space_for(10, 0, 30), Space::Reserved);
        // The attempt has already written its first 30.
        assert_eq!(disk.space_for(70, 30, 0), Space::Reserved);
        assert_eq!(disk.space_for(71, 30, 0), Space::Short);
        assert_eq!(disk.space_for(101, 30, 0), Space::TooSmall);
        // It has it all already.
        assert_eq!(disk.space_for(30, 30, 60), Space::Reserved);
    }

    #[test]
    fn an_interrupted_removal_can_be_finished() {
        let folder = tempfile::tempdir().unwrap();
        let top = folder.path().join("attempt");
        let fill = || {
            for (a, b) in (0..20).flat_map(|a| (0..20).map(move |b| (a, b))) {
                let inner = top.join(format!("work/{a}/{b}/c"));
                fs::create_dir_all(&inner).unwrap();
                fs::write(inner.join("file"), "x").unwrap();
            }
        };
        fill();
        // Two at once get in each other's way at every step.
        std::thread::scope(|threads| {
            let other = threads.spawn(|| remove(&top));
            remove(&top).unwrap();
            other.join().unwrap().unwrap();
        });
        assert!(!top.exists());

        // What an interrupted run leaves: some folders moved, others not yet.
        fill();
        for (number, name) in ["1", "2", "3"].iter().enumerate() {
            fs::rename(top.join("work").join(name), top.join(format!("removed-{number}"))).unwrap();
        }
        remove(&top).unwrap();
        assert!(!top.exists());
    }
}
