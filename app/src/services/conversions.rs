//! Finds conversions that got lost, for example because a worker was killed or the queue was emptied.

use laravel::db;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::jobs::{convert_version, cover_photos};
use crate::models::{DatasetVersion, Status};
use crate::services::deletions::LATEST_WRITE_HOURS;
use crate::services::fair_queue::{self, Work};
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
        // Trouble with one must not keep the others.
        match remove_maps_if_failed(files, version.id, Some(settled)).await {
            Ok(true) => done += 1,
            Ok(false) => {}
            Err(error) => laravel::report(error),
        }
    }

    Ok(done)
}

/// Removes the maps of a version if it is still failed, and is done with one that failed before `settled`. Returns
/// whether it is.
///
/// Its owner may have it converted again at any moment. The lock makes that wait, or this finds it converting, so that
/// the maps of a new conversion are never removed.
pub async fn remove_maps_if_failed(files: &LargeFiles, id: Uuid, settled: Option<Timestamp>) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let failed = DatasetVersion::query()
            .filter(DatasetVersion::id.eq(id) & DatasetVersion::status.eq(Status::Failed))
            .lock_for_update()
            .first()
            .await?;
        let Some(failed) = failed else {
            return Ok(false);
        };
        let is_settled = settled.is_some_and(|settled| failed.updated_at < settled);
        files.remove_folder(&format!("derived/{id}")).await?;
        if is_settled {
            db::query!("UPDATE dataset_versions SET derived_bytes = 0 WHERE id = {id}")
                .update()
                .await?;
        }
        Ok(is_settled)
    })
    .await
}

/// Sends a new job for each version that waits for one in vain. Returns how many.
pub async fn send_again() -> laravel::Result<usize> {
    fair_queue::send_lost(Work::Convert).await
}
