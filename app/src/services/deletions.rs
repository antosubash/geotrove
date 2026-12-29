//! Deletes datasets for good. The rows go at once, and with them all access. The files follow, and
//! `dataset_deletions` remembers which. Single photos go the same way, with `image_deletions`.

use laravel::db;
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::jobs::DeleteFiles;
use crate::models::{Dataset, DatasetDeletion, DatasetVersion, Image, ImageDeletion, Invitation};
use crate::services::access_requests;
use crate::services::fair_queue;
use crate::services::large_files::LargeFiles;
use crate::services::presentations;

/// The folders in the storage that hold a folder for each version.
const FOLDERS: [&str; 4] = ["originals", "derived", "attachments", "images"];

/// A request that began before a deletion may still store something afterwards. None takes longer: the
/// longest is a part of an upload, with one hour.
pub const LATEST_WRITE_HOURS: i64 = 2;

/// Whoever deletes a dataset types `delete` first.
pub fn confirm(typed: &str) -> laravel::Result<()> {
    // A phone starts a word with a capital and may add a space.
    if !typed.trim().eq_ignore_ascii_case("delete") {
        invalid!(confirmation => lang::get!("Type the word delete to confirm."));
    }

    Ok(())
}

/// Deletes a dataset with all its versions, whatever they are doing. Doing it twice changes nothing. The dataset must
/// still belong to the owner it was loaded with.
pub async fn delete(dataset: &Dataset) -> laravel::Result<()> {
    let id = dataset.id;
    db::transaction(async |_| {
        // Before the dataset, because someone who accepts one right now holds it until they have access.
        Invitation::query()
            .filter(Invitation::dataset_id.eq(id))
            .lock_for_update()
            .get()
            .await?;
        // An upload that starts now waits here, and then finds no dataset.
        let Some(found) = Dataset::query()
            .filter(Dataset::id.eq(id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };
        if found.owner_id != dataset.owner_id {
            return Err(laravel::abort(404));
        }
        let versions = DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(id))
            .order_by(DatasetVersion::id.asc())
            .lock_for_update()
            .get()
            .await?;

        let now = laravel::now();
        presentations::forget(&versions.iter().map(|version| version.id).collect::<Vec<_>>()).await?;
        let version_ids = versions.iter().map(|version| Some(version.id));
        for version_id in std::iter::once(None).chain(version_ids) {
            create!(DatasetDeletion {
                dataset_id: id,
                version_id: version_id,
                deleted_at: &now,
            })
            .await?;
        }
        DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(id))
            .delete()
            .await?;
        access_requests::end_with(id).await?;
        let owner_id = found.owner_id;
        found.delete().await?;
        fair_queue::send_for_after_commit([owner_id]).await?;

        Ok(())
    })
    .await?;

    // The dataset is gone already, so trouble here is not the owner's. The hourly command does it then.
    if let Err(error) = (DeleteFiles { dataset_id: id }).dispatch().await {
        laravel::report(error);
    }

    Ok(())
}

/// Whether a version was deleted with its dataset. Ask this before removing files, and not whether the version is
/// missing: a wrong answer to that would remove files that are still needed.
pub async fn is_deleted(version_id: Uuid) -> laravel::Result<bool> {
    DatasetDeletion::query()
        .filter(DatasetDeletion::version_id.eq(version_id))
        .exists()
        .await
}

/// Removes the files of one deleted dataset.
pub async fn remove_files_of(files: &LargeFiles, dataset_id: Uuid) -> laravel::Result<()> {
    let deletions = DatasetDeletion::query()
        .filter(DatasetDeletion::dataset_id.eq(dataset_id) & DatasetDeletion::version_id.is_not_null())
        .get()
        .await?;
    for version_id in deletions.iter().filter_map(|deletion| deletion.version_id) {
        remove_files(files, version_id).await?;
    }

    Ok(())
}

/// Removes the files of all deleted versions, until nothing can add to them any more. Returns how many
/// versions are done with.
pub async fn clean(files: &LargeFiles) -> laravel::Result<usize> {
    let deletions = DatasetDeletion::query()
        .filter(DatasetDeletion::version_id.is_not_null() & DatasetDeletion::files_deleted_at.is_null())
        .get()
        .await?;
    let settled = laravel::now().minus(LATEST_WRITE_HOURS.hours()).into();
    // Restoring an old backup deletes by the list of a newer one, but leaves what presentations hold.
    let versions = deletions.iter().filter_map(|deletion| deletion.version_id).collect();
    let is_forgotten = match presentations::forget_restored(versions).await {
        Ok(()) => true,
        Err(error) => {
            laravel::report(error);
            false
        }
    };

    let mut done = 0;
    for mut deletion in deletions {
        let Some(version_id) = deletion.version_id else {
            continue;
        };
        // Trouble with one must not keep the others.
        if let Err(error) = remove_files(files, version_id).await {
            laravel::report(error);
        } else if is_forgotten && deletion.deleted_at < settled {
            update!(deletion {
                files_deleted_at: laravel::now()
            })
            .await?;
            done += 1;
        }
    }

    Ok(done)
}

/// Removes the files of a photo, if it was deleted.
pub async fn remove_files_of_photo(files: &LargeFiles, version_id: Uuid, image_id: Uuid) -> laravel::Result<()> {
    let is_deleted = ImageDeletion::query()
        .filter(ImageDeletion::image_id.eq(image_id) & ImageDeletion::version_id.eq(version_id))
        .exists()
        .await?;
    if is_deleted {
        files.remove_folder(&Image::folder(version_id, image_id)).await?;
    }

    Ok(())
}

/// The same as `clean`, for photos that were deleted one by one.
pub async fn clean_photos(files: &LargeFiles) -> laravel::Result<usize> {
    let deletions = ImageDeletion::query()
        .filter(ImageDeletion::files_deleted_at.is_null())
        .get()
        .await?;
    let settled = laravel::now().minus(LATEST_WRITE_HOURS.hours()).into();

    let mut done = 0;
    for mut deletion in deletions {
        let folder = Image::folder(deletion.version_id, deletion.image_id);
        if let Err(error) = files.remove_folder(&folder).await {
            laravel::report(error);
        } else if deletion.deleted_at < settled {
            update!(deletion {
                files_deleted_at: laravel::now()
            })
            .await?;
            done += 1;
        }
    }

    Ok(done)
}

/// Removes everything that the storage holds of a version, unfinished uploads included.
pub async fn remove_files(files: &LargeFiles, version_id: Uuid) -> laravel::Result<()> {
    for folder in FOLDERS {
        files.remove_folder(&format!("{folder}/{version_id}")).await?;
    }

    Ok(())
}

/// Gives the usual 404 when a row could not be added because its dataset was deleted a moment before.
pub fn gone_is_404<T>(added: laravel::Result<T>) -> laravel::Result<T> {
    added.map_err(|error| {
        if db::is_foreign_key_violation(&error) {
            laravel::abort(404)
        } else {
            error
        }
    })
}
