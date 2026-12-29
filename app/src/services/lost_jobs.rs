//! Finds work on versions whose job got lost, for example because the queue was emptied. For jobs that are unique per
//! version and carry its id as `version_id`.

use std::collections::HashSet;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{cache, db};

use crate::models::{DatasetVersion, Status};

/// The versions in this status that have waited for a while without a job of this name.
pub async fn versions(status: Status, job: &str) -> laravel::Result<Vec<DatasetVersion>> {
    // A request that has just changed the status may be about to send its job.
    let before: Timestamp = laravel::now().minus(10.minutes()).into();
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(status) & DatasetVersion::updated_at.lt(before))
        .get()
        .await?;

    let queued = queued(job).await?;

    Ok(versions
        .into_iter()
        .filter(|version| !queued.contains(&version.id))
        .collect())
}

/// Those of the versions that have no job with this name. The queue takes a new one for each.
pub async fn without_job(versions: Vec<Uuid>, job: &str) -> laravel::Result<Vec<Uuid>> {
    let queued = queued(job).await?;

    let mut lost = Vec::new();
    for id in versions {
        if queued.contains(&id) {
            continue;
        }
        forget(job, id).await?;
        lost.push(id);
    }

    Ok(lost)
}

/// Lets the queue take a new job for this version. Only for one without a job: the lost job still holds the lock, and
/// with it the queue would ignore the new one.
pub async fn forget(job: &str, version_id: Uuid) -> laravel::Result<()> {
    cache::lock(&lock_name(job, version_id), 1.seconds())?
        .force_release()
        .await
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
