//! Finds work on versions whose job got lost, for example because the queue was emptied. For jobs that are unique per
//! version and carry its id as `version_id`.

use std::collections::HashSet;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{cache, db};

use crate::models::{DatasetVersion, Status};

/// The versions in this status that wait in vain for the job with this name.
pub async fn versions(status: Status, job: &str) -> laravel::Result<Vec<Uuid>> {
    // A request that has just changed the status may be about to send its job.
    let before: Timestamp = laravel::now().minus(10.minutes()).into();
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(status) & DatasetVersion::updated_at.lt(before))
        .get()
        .await?;

    let ids = versions.iter().map(|version| version.id).collect();
    without_job(ids, job).await
}

/// Those of the versions that have no job with this name. The queue takes a new one for each.
pub async fn without_job(versions: Vec<Uuid>, job: &str) -> laravel::Result<Vec<Uuid>> {
    let queued = queued(job).await?;

    let mut lost = Vec::new();
    for id in versions {
        if queued.contains(&id) {
            continue;
        }
        // The lost job still holds the lock, and with it the queue would ignore the new one.
        cache::lock(&lock_name(job, id), 1.seconds())?.force_release().await?;
        lost.push(id);
    }

    Ok(lost)
}

/// The versions with a waiting or running job of this name.
pub async fn queued(job: &str) -> laravel::Result<HashSet<Uuid>> {
    let rows = db::query!(
        "SELECT payload::json #>> '{{data,version_id}}' AS version_id FROM jobs WHERE payload::json ->> 'job' = {job}"
    )
    .select()
    .await?;

    rows.iter()
        .map(|row| Ok(row.try_get::<String>("version_id")?.parse()?))
        .collect()
}

/// The lock of a unique job, as Laravel names it.
fn lock_name(job: &str, version_id: Uuid) -> String {
    format!("laravel:unique:{}:{job}:{version_id}", job.len())
}
