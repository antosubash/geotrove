//! Finds conversions that got lost, for example because a worker was killed or the queue was emptied.

use laravel::db;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::jobs::{ConvertVersion, convert_version, cover_photos};
use crate::models::{DatasetVersion, Status};
use crate::services::deletions::LATEST_WRITE_HOURS;
use crate::services::large_files::LargeFiles;
use crate::services::lost_jobs;
use crate::services::scratch::Scratch;

/// Removes what no waiting or running job needs any more from the scratch disk.
pub async fn remove_leftovers(scratch: &Scratch) -> laravel::Result<usize> {
    // In this order: a job that starts in between must not lose its folder.
    let versions = scratch.versions().await?;
    let mut queued = lost_jobs::queued(convert_version::NAME).await?;
    queued.extend(lost_jobs::queued(cover_photos::NAME).await?);

    let mut removed = 0;
    for id in versions {
        if queued.contains(&id) {
            continue;
        }
        // Trouble with one must not keep the others.
        match scratch.end_all(id).await {
            Ok(true) => removed += 1,
            Ok(false) => laravel::report(laravel::Error::msg("the converter does not answer")),
            Err(error) => laravel::report(error),
        }
    }

    Ok(removed)
}

/// Removes the maps that failed conversions left in the storage, which the job could not do if the storage was down.
/// A worker that was taken over may still store a map a while after the failure, so a fresh one is looked at again.
/// A failed version with `derived_bytes` of 0 is done with. Returns how many were finished.
pub async fn remove_failed_maps(files: &LargeFiles) -> laravel::Result<usize> {
    let failed = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(Status::Failed) & DatasetVersion::derived_bytes.is_null())
        .get()
        .await?;
    let settled = laravel::now().minus(LATEST_WRITE_HOURS.hours()).into();

    let mut done = 0;
    for version in failed {
        let id: Uuid = version.id;
        // Trouble with one must not keep the others.
        if let Err(error) = files.remove_folder(&format!("derived/{id}")).await {
            laravel::report(error);
        } else if version.updated_at < settled {
            db::query!("UPDATE dataset_versions SET derived_bytes = 0 WHERE id = {id} AND status = 'failed'")
                .update()
                .await?;
            done += 1;
        }
    }

    Ok(done)
}

/// Sends a new job for each version that waits for one in vain. Returns how many.
pub async fn send_again() -> laravel::Result<usize> {
    let versions = lost_jobs::versions(Status::Converting, convert_version::NAME).await?;
    for &version_id in &versions {
        ConvertVersion { version_id }.dispatch().await?;
    }

    Ok(versions.len())
}
