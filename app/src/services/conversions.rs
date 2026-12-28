//! Finds conversions that got lost, for example because a worker was killed or the queue was emptied.

use crate::jobs::{ConvertVersion, convert_version, cover_photos};
use crate::models::Status;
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

/// Sends a new job for each version that waits for one in vain. Returns how many.
pub async fn send_again() -> laravel::Result<usize> {
    let versions = lost_jobs::versions(Status::Converting, convert_version::NAME).await?;
    for &version_id in &versions {
        ConvertVersion { version_id }.dispatch().await?;
    }

    Ok(versions.len())
}
