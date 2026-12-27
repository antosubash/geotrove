//! Finds conversions that got lost, for example because a worker was killed or the queue was emptied.

use std::collections::HashSet;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{cache, db};

use crate::jobs::{ConvertVersion, convert_version};
use crate::models::{DatasetVersion, Status};
use crate::services::scratch::Scratch;

/// Removes what no waiting or running job needs any more from the scratch disk.
pub async fn remove_leftovers(scratch: &Scratch) -> laravel::Result<usize> {
    // In this order: a job that starts in between must not lose its folder.
    let versions = scratch.versions().await?;
    let queued = queued().await?;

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
    // An upload that has just ended may be about to send its job.
    let before: Timestamp = laravel::now().minus(10.minutes()).into();
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(Status::Converting) & DatasetVersion::updated_at.lt(before))
        .get()
        .await?;
    let queued = queued().await?;

    let mut sent = 0;
    for version_id in versions.iter().map(|version| version.id) {
        if queued.contains(&version_id) {
            continue;
        }
        // The lost job still holds the lock, and with it the queue would ignore the new one.
        cache::lock(&lock_name(version_id), 1.seconds())?
            .force_release()
            .await?;
        ConvertVersion { version_id }.dispatch().await?;
        sent += 1;
    }

    Ok(sent)
}

/// The versions with a waiting or running job.
async fn queued() -> laravel::Result<HashSet<Uuid>> {
    let name = convert_version::NAME;
    let rows = db::query!(
        "SELECT payload::json #>> '{{data,version_id}}' AS version_id FROM jobs WHERE payload::json ->> 'job' = {name}"
    )
    .select()
    .await?;

    rows.iter()
        .map(|row| Ok(row.try_get::<String>("version_id")?.parse()?))
        .collect()
}

/// The lock of a unique job, as Laravel names it.
fn lock_name(version_id: Uuid) -> String {
    let name = convert_version::NAME;
    format!("laravel:unique:{}:{name}:{version_id}", name.len())
}
