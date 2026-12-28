//! What happens to the photos of an archive once the converter has unpacked them and made clean copies.

use std::path::{Path, PathBuf};
use std::{fs, iter};

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::DateTime;
use laravel::{db, storage};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::jobs::TellAboutFile;
use crate::models::{Dataset, DatasetVersion, Image, ImageSize, ImageState, Kind, Status};
use crate::services::collections;
use crate::services::large_files::LargeFiles;
use crate::services::scratch::{Attempt, Scratch};
use crate::services::versions;

pub enum Imported {
    Stored,
    /// Another worker has taken over, or has finished already.
    NotWanted,
    /// Another archive of the same collection is being stored. Until it is, nobody knows which photos are new.
    MustWait,
    /// The converter gave a result that cannot be used.
    Unusable,
}

/// The converter's answer, as the plan describes it.
#[derive(Deserialize)]
struct Unpacked {
    photos: Vec<Photo>,
    duplicates: u64,
    skipped: u64,
}

#[derive(Deserialize)]
struct Photo {
    name: String,
    folder: Option<String>,
    checksum: Option<String>,
    taken_at: Option<String>,
    position: Option<[f64; 2]>,
    direction: Option<f64>,
    /// Why there are no copies.
    reason: Option<String>,
}

impl Photo {
    fn is_usable(&self, work: &Path) -> bool {
        let is_text = !self.name.is_empty() && self.name.chars().count() <= 255 && !self.name.contains('\0');
        let is_reason = !self.reason.as_ref().is_some_and(|reason| reason.contains('\0'));
        let is_place = self
            .position
            .is_none_or(|[longitude, latitude]| longitude.abs() <= 180.0 && latitude.abs() <= 90.0);
        let is_stored = match (&self.folder, &self.checksum) {
            (Some(folder), Some(checksum)) => {
                let is_sum =
                    checksum.len() == 64 && checksum.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
                let copies = ImageSize::ALL.iter().filter(|_| self.reason.is_none());
                let names = iter::once("original.jpg").chain(copies.map(|size| size.file_name()));
                is_sum && has_plain_files(work, folder, names)
            }
            (None, None) => self.reason.is_some(),
            _ => false,
        };

        is_text && is_reason && is_place && is_stored && self.direction.is_none_or(f64::is_finite)
    }
}

/// Whether a folder that the converter names is one, and holds these files.
///
/// The converter checks this too. But what opened the photo may have been taken over by it, and a link could lead to
/// anything that this worker can read.
pub fn has_plain_files<'a>(work: &Path, folder: &str, names: impl IntoIterator<Item = &'a str>) -> bool {
    let Some(number) = folder.strip_prefix("photos/") else {
        return false;
    };
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let kind = |path: &Path| fs::symlink_metadata(path).map(|about| about.file_type());
    let is_folder = |path: &Path| kind(path).is_ok_and(|kind| kind.is_dir());
    let is_file = |name: &str| kind(&work.join(folder).join(name)).is_ok_and(|kind| kind.is_file());

    is_folder(&work.join("photos")) && is_folder(&work.join(folder)) && names.into_iter().all(is_file)
}

/// Stores the photos one by one, and with that ends the conversion. It may be stopped at any point and run again.
pub async fn import(
    version: &DatasetVersion,
    attempt: Attempt,
    value: Value,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<Imported> {
    let work = scratch.folder(attempt).join("work");
    let unpacked = match Unpacked::deserialize(value) {
        Ok(unpacked) if unpacked.photos.iter().all(|photo| photo.is_usable(&work)) => unpacked,
        result => {
            tracing::warn!(version = %version.id, error = ?result.err(), "the converter gave photos that cannot be used");
            return Ok(Imported::Unusable);
        }
    };
    if !scratch.is_current(attempt).await? || !remove_photos(version.id, Status::Converting, files).await? {
        return Ok(Imported::NotWanted);
    }

    let rows = match add_rows(version, attempt, &unpacked.photos, scratch).await? {
        Added::Rows(rows) => rows,
        Added::MustWait => return Ok(Imported::MustWait),
        Added::NotWanted => return Ok(Imported::NotWanted),
    };
    let mut stored_bytes = 0;
    for (id, photo) in &rows {
        // An archive can take long, and another worker may have started again in the meantime.
        if !scratch.is_current(attempt).await? {
            return Ok(Imported::NotWanted);
        }
        if let Some(folder) = &photo.folder {
            let photo = Stored {
                id: *id,
                folder: &work.join(folder),
                run_id: photo.reason.is_none().then(laravel::str::uuid7),
            };
            let Some(bytes) = store(&photo, version.id, files).await? else {
                return Ok(Imported::NotWanted);
            };
            stored_bytes += bytes;
        }
    }

    let known = unpacked.photos.len() - rows.len();
    let meta = json!({
        "photos": rows.len(),
        "duplicates": unpacked.duplicates + known as u64,
        "skipped": unpacked.skipped,
    });
    let stored_bytes = i64::try_from(stored_bytes)?;
    let is_ready = db::transaction(async |_| {
        let released_at = versions::release_date(version).await?;
        if lock_status(version.id).await? != Some(Status::Converting) || !scratch.is_current(attempt).await? {
            return Ok(false);
        }
        let (id, now): (Uuid, Timestamp) = (version.id, laravel::now().into());
        db::query!(
            "UPDATE dataset_versions SET status = 'ready', meta = {meta}, derived_bytes = {stored_bytes}, failure_reason = NULL,
                 updated_at = {now}, released_at = {released_at}
             WHERE id = {id}"
        )
        .update()
        .await?;
        TellAboutFile { version_id: id }.dispatch().await?;
        Ok(true)
    })
    .await?;
    if !is_ready {
        return Ok(Imported::NotWanted);
    }
    // The photos are safe, so this is no reason to fail. The hourly clean-up tries again.
    clean_up(Some(version.id)).await.unwrap_or_else(laravel::report);

    Ok(Imported::Stored)
}

/// Whether another archive of the collection is being stored. Its photos may still disappear, so nobody can say yet
/// which ones of this archive are new.
pub async fn must_wait(version: &DatasetVersion) -> laravel::Result<bool> {
    Image::query()
        .filter(
            Image::dataset_id.eq(version.dataset_id)
                & Image::version_id.ne(version.id)
                & Image::version.exists_where(DatasetVersion::status.ne(Status::Ready)),
        )
        .exists()
        .await
}

/// Whoever adds, removes or completes the photos of a version holds this lock, so that two workers never mix theirs.
/// Under it, `Scratch::is_current` stays true until a new worker gets the lock and sees what this one did.
///
/// Returns nothing for a version that was deleted.
pub async fn lock_status(version_id: Uuid) -> laravel::Result<Option<Status>> {
    let version = DatasetVersion::query()
        .filter(DatasetVersion::id.eq(version_id))
        .lock_for_update()
        .first()
        .await?;

    Ok(version.map(|version| version.status))
}

enum Added<'a> {
    Rows(Vec<(Uuid, &'a Photo)>),
    MustWait,
    NotWanted,
}

/// The rows come before the files, so that the clean-up finds whatever a crash leaves in the storage. Photos that the
/// collection has already get none.
async fn add_rows<'a>(
    version: &DatasetVersion,
    attempt: Attempt,
    photos: &'a [Photo],
    scratch: &Scratch,
) -> laravel::Result<Added<'a>> {
    db::transaction(async |_| {
        let Some(dataset) = Dataset::query()
            .filter(Dataset::id.eq(version.dataset_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Added::NotWanted);
        };
        if lock_status(version.id).await? != Some(Status::Converting) || !scratch.is_current(attempt).await? {
            return Ok(Added::NotWanted);
        }
        if must_wait(version).await? {
            return Ok(Added::MustWait);
        }

        let licence = collections::licence_of_photos(&dataset.licence);
        let mut rows = Vec::new();
        for photo in photos {
            let id = laravel::str::uuid7();
            let state = match photo.reason {
                Some(_) => ImageState::Failed,
                None => ImageState::Waiting,
            };
            let (longitude, latitude) = (photo.position.map(|[x, _]| x), photo.position.map(|[_, y]| y));
            let (dataset_id, version_id) = (dataset.id, version.id);
            let now: Timestamp = laravel::now().into();
            // Cameras write nonsense at times.
            let taken_at: Option<DateTime> = photo.taken_at.as_ref().and_then(|time| time.parse().ok());
            let Photo {
                name,
                checksum,
                reason,
                direction,
                ..
            } = photo;
            let added = db::query!(
                "INSERT INTO images (id, dataset_id, version_id, name, checksum, taken_at, position, direction,
                                     licence, state, failure_reason, created_at, updated_at)
                 VALUES ({id}, {dataset_id}, {version_id}, {name}, {checksum}, {taken_at},
                         ST_SetSRID(ST_MakePoint({longitude}, {latitude}), 4326), {direction},
                         {licence}, {state}, {reason}, {now}, {now})
                 ON CONFLICT (dataset_id, checksum) DO NOTHING"
            )
            .update()
            .await?;
            if added > 0 {
                rows.push((id, photo));
            }
        }

        Ok(Added::Rows(rows))
    })
    .await
}

/// Stores one photo and returns the size of its files, or nothing if its row is gone, because someone else has cleaned up.
async fn store(photo: &Stored<'_>, version_id: Uuid, files: &LargeFiles) -> laravel::Result<Option<u64>> {
    let id = photo.id;
    let result = store_files(photo, version_id, files).await;

    let is_there = db::transaction(async |_| {
        // Whoever cleans up deletes the files first and then the rows, so a row alone says nothing.
        lock_status(version_id).await?;
        if result.is_err() {
            return Image::query().filter(Image::id.eq(id)).exists().await;
        }
        let (original_key, run_id) = (Image::original_key_of(version_id, id), photo.run_id);
        let now: Timestamp = laravel::now().into();
        let updated = db::query!(
            "UPDATE images SET original_key = {original_key}, current_run_id = {run_id}, updated_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        if let Some(run_id) = run_id.filter(|_| updated > 0) {
            // Without models, because nothing has looked for faces and number plates yet. `CoverPhotos` does.
            db::query!(
                "INSERT INTO image_runs (id, image_id, models, areas, unsure, created_at)
                 VALUES ({run_id}, {id}, '[]', '[]', '[]', {now})"
            )
            .insert()
            .await?;
        }
        Ok(updated > 0)
    })
    .await?;
    if !is_there {
        files.remove_folder(&Image::folder(version_id, id)).await?;
        return Ok(None);
    }

    result.map(Some)
}

/// A photo with files, on its way from the scratch disk to the storage.
struct Stored<'a> {
    id: Uuid,
    folder: &'a Path,
    /// Nothing for a photo without copies.
    run_id: Option<Uuid>,
}

impl Stored<'_> {
    /// The files that go to the storage.
    fn files(&self, version_id: Uuid) -> Vec<(String, PathBuf)> {
        let original = (
            Image::original_key_of(version_id, self.id),
            self.folder.join("original.jpg"),
        );
        let copies = self.run_id.into_iter().flat_map(|run_id| {
            ImageSize::ALL.map(|size| {
                (
                    Image::copy_key(version_id, self.id, run_id, size),
                    self.folder.join(size.file_name()),
                )
            })
        });

        iter::once(original).chain(copies).collect()
    }
}

/// Returns how many bytes the files have.
async fn store_files(photo: &Stored<'_>, version_id: Uuid, files: &LargeFiles) -> laravel::Result<u64> {
    let mut bytes = 0;
    for (key, path) in photo.files(version_id) {
        bytes += fs::metadata(&path)?.len();
        files.store_file(&key, &path).await?;
    }

    Ok(bytes)
}

/// Removes what an attempt that did not end well has stored. Returns false, and removes nothing, if the version does
/// not have this status any more.
async fn remove_photos(version_id: Uuid, status: Status, files: &LargeFiles) -> laravel::Result<bool> {
    db::transaction(async |_| {
        if lock_status(version_id).await? != Some(status) {
            return Ok(false);
        }
        files.remove_folder(&Image::folder_of(version_id)).await?;
        Image::query().filter(Image::version_id.eq(version_id)).delete().await?;
        Ok(true)
    })
    .await
}

/// Deletes the archives that are no longer needed, because each holds every original, and the photos of those that
/// failed. Looks at one version, or at all.
pub async fn clean_up(version_id: Option<Uuid>) -> laravel::Result<()> {
    let ended = DatasetVersion::status.is_in([Status::Ready, Status::Failed]);
    let mut waiting = DatasetVersion::query()
        .filter(DatasetVersion::kind.eq(Kind::Images) & DatasetVersion::original_deleted_at.is_null() & ended);
    if let Some(id) = version_id {
        waiting = waiting.filter(DatasetVersion::id.eq(id));
    }
    let files = laravel::resolve::<LargeFiles>().await?;
    for version in waiting.get().await? {
        // Trouble with one must not keep the others.
        if let Err(error) = clean_up_one(&version, &files).await {
            laravel::report(error);
        }
    }

    Ok(())
}

async fn clean_up_one(version: &DatasetVersion, files: &LargeFiles) -> laravel::Result<()> {
    if version.status == Status::Failed {
        remove_photos(version.id, Status::Failed, files).await?;
    }
    storage::disk("s3")?.delete(&version.original_key).await?;
    let (id, now): (Uuid, Timestamp) = (version.id, laravel::now().into());
    db::query!("UPDATE dataset_versions SET original_deleted_at = {now} WHERE id = {id}")
        .update()
        .await?;

    Ok(())
}
