use std::fs;

use laravel::container::Inject;
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::queue::{Attempt, Queueable, job};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::models::{DatasetVersion, Kind, Meta, Status};
use crate::services::large_files::{LargeFiles, PART_SIZE};
use crate::services::scratch::{self, Scratch, Space};

/// The name of the job in the queue.
pub const NAME: &str = "versions.convert";

/// Turns an uploaded original into its map-ready copy.
#[derive(Queueable)]
pub struct ConvertVersion {
    pub version_id: Uuid,
}

/// The file is to blame, or this server for good. The owner reads the reason, and nobody tries again.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct Refused(String);

enum Outcome {
    Done,
    /// Try again in this many minutes, because of something that is nobody's fault.
    Later(i64),
}

#[derive(Deserialize)]
struct Size {
    bytes: i64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    Converted { meta: Value },
    Refused { reason: String },
}

// Plain `tries` would count each wait for disk space. The lock ends by itself, so a job that was lost can be sent again.
#[job(
    name = "versions.convert",
    // Has a worker of its own, so that emails never wait for a file that takes hours.
    queue = "conversions",
    unique_for = 8.days(),
    timeout = 24.hours(),
    retry_for = 7.days(),
    max_errors = 3,
    backoff = 1.minutes(),
)]
impl ConvertVersion {
    fn unique_id(&self) -> Uuid {
        self.version_id
    }

    pub async fn handle(
        self,
        job: &Attempt,
        files: Inject<LargeFiles>,
        scratch: Inject<Scratch>,
    ) -> laravel::Result<()> {
        let version = DatasetVersion::find(self.version_id).await?;
        let Some(version) = version.filter(|version| version.status == Status::Converting) else {
            return Ok(());
        };
        // A worker that was killed leaves its attempt behind.
        if !scratch.end_all(version.id).await? {
            job.release(1.minutes());
            return Ok(());
        }

        let attempt = scratch::Attempt {
            version_id: version.id,
            id: laravel::str::uuid7(),
        };
        let outcome = convert(version, attempt, &files, &scratch).await;
        match scratch.end(attempt).await {
            Ok(true) => {}
            // The hourly clean-up tries again.
            Ok(false) => tracing::warn!(version = %attempt.version_id, "the converter does not stop"),
            Err(error) => laravel::report(error),
        }

        match outcome {
            Ok(Outcome::Done) => {}
            Ok(Outcome::Later(delay)) => job.release(delay.minutes()),
            Err(error) if error.is::<Refused>() => job.fail(error),
            Err(error) => return Err(error),
        }
        Ok(())
    }

    async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        // Without a reason, the page says that the server is to blame.
        let reason = error.downcast_ref::<Refused>().map(|Refused(reason)| reason.clone());
        let (id, now): (Uuid, Timestamp) = (self.version_id, laravel::now().into());
        db::query!(
            "UPDATE dataset_versions SET status = 'failed', failure_reason = {reason}, updated_at = {now}
             WHERE id = {id} AND status = 'converting'"
        )
        .update()
        .await?;

        Ok(())
    }
}

async fn convert(
    mut version: DatasetVersion,
    attempt: scratch::Attempt,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<Outcome> {
    // Shorter than the job may take, so that there is time to clean up.
    let end: Timestamp = laravel::now().plus(23.hours()).into();
    let has_space = async |version: &mut DatasetVersion, bytes: i64| {
        let reason = match scratch.reserve(attempt, bytes).await? {
            Space::TooSmall => {
                return Err(refused("This file needs more disk space than the server has"));
            }
            Space::Short => Some("Waiting for disk space"),
            Space::Reserved => None,
        };
        if version.failure_reason.as_deref() != reason {
            update!(version {
                failure_reason: reason.map(str::to_owned)
            })
            .await?;
        }
        laravel::Result::Ok(reason.is_none())
    };

    let known = version.convert_bytes.unwrap_or(0);
    let bytes = version.size_bytes.saturating_add(known);
    if !has_space(&mut version, bytes).await? {
        return Ok(Outcome::Later(10));
    }
    fetch(&version, attempt, files, scratch).await?;
    scratch.write(attempt, "job.json", &json!({ "kind": version.kind }).to_string())?;

    // A converter that is not there says nothing about the file.
    if !scratch
        .wait_for(attempt, &["work", "stopped"], laravel::now().plus(5.minutes()).into())
        .await
    {
        return Ok(Outcome::Later(1));
    }
    let too_long = || refused("This file takes too long to convert");
    if !scratch.wait_for(attempt, &["size.json", "stopped"], end).await {
        return Err(too_long());
    }
    if let Some(Size { bytes }) = scratch.read(attempt, "size.json")? {
        // The result and the temporary files together needed up to 1.73 times the announced size.
        let needed = bytes.saturating_mul(2);
        if version.convert_bytes != Some(needed) {
            update!(version {
                convert_bytes: Some(needed)
            })
            .await?;
        }
        let bytes = version.size_bytes.saturating_add(needed);
        if needed > known && !has_space(&mut version, bytes).await? {
            return Ok(Outcome::Later(10));
        }
        scratch.write(attempt, "go", "")?;
    }

    // After `stopped`, nothing changes the output any more.
    if !scratch.wait_for(attempt, &["stopped"], end).await {
        return Err(too_long());
    }
    let meta = match scratch.read(attempt, "result.json")? {
        Some(Answer::Converted { meta }) => meta,
        Some(Answer::Refused { reason }) => return Err(refused(reason)),
        None => return Err(laravel::Error::msg("the converter stopped without a result")),
    };
    store(version, attempt, meta, files, scratch).await?;

    Ok(Outcome::Done)
}

/// Copies the original to the converter. Reads it in parts, because the storage closes long downloads.
async fn fetch(
    version: &DatasetVersion,
    attempt: scratch::Attempt,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<()> {
    let name = match version.kind {
        Kind::Raster => "source.tif",
        Kind::Vector => "source.gpkg",
    };
    let folder = scratch.folder(attempt).join("source");
    fs::create_dir_all(&folder)?;
    let mut file = tokio::fs::File::create(folder.join(name)).await?;

    let size = version.size_bytes.unsigned_abs();
    let mut position = 0;
    while position < size {
        let mut part = files
            .read(&version.original_key, position..size.min(position + PART_SIZE))
            .await?;
        let before = position;
        while let Some(chunk) = part.try_next().await? {
            file.write_all(&chunk).await?;
            position += chunk.len() as u64;
        }
        if position == before {
            return Err(laravel::Error::msg("the storage sent nothing"));
        }
    }
    file.flush().await?;

    Ok(())
}

/// Keeps the converter's output, and with that ends the conversion.
async fn store(
    version: DatasetVersion,
    attempt: scratch::Attempt,
    value: Value,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<()> {
    let output = scratch.folder(attempt).join("work").join(version.derived_name());
    // The converter checks both too. But what opened the file may have been taken over by it.
    let is_file = fs::symlink_metadata(&output).is_ok_and(|about| about.is_file());
    let meta = match Meta::read(version.kind, &value) {
        Ok(meta) if is_file => meta,
        result => {
            tracing::warn!(version = %version.id, is_file, error = ?result.err(), "the converter gave a result that cannot be used");
            return Err(refused("This file could not be turned into a map"));
        }
    };

    // Two workers at once must not write to the same place.
    if !scratch.is_current(attempt).await? {
        return Err(laravel::Error::msg("another worker has taken over this version"));
    }
    files.store_file(&version.derived_key(), &output).await?;

    let [west, south, east, north] = meta.extent().bounds;
    let id = version.id;
    let now: Timestamp = laravel::now().into();
    db::query!(
        "UPDATE dataset_versions
         SET status = 'ready', meta = {value}, failure_reason = NULL, updated_at = {now},
             footprint = ST_MakeEnvelope({west}, {south}, {east}, {north}, 4326)
         WHERE id = {id} AND status = 'converting'"
    )
    .update()
    .await?;

    Ok(())
}

fn refused(reason: impl Into<String>) -> laravel::Error {
    Refused(reason.into()).into()
}
