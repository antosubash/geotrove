use std::fs;
use std::path::PathBuf;
use std::pin::pin;

use laravel::container::Inject;
use laravel::prelude::*;
use laravel::queue::{Attempt, Queueable, job};
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::time::Timestamp;
use laravel::{db, task};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::models::{DatasetKind, DatasetVersion, Kind, Meta, Status, table_name};
use crate::services::images::{self, Imported};
use crate::services::large_files::LargeFiles;
use crate::services::scratch::{self, Scratch, Space};
use crate::services::uploads::kind_of;
use crate::services::{deletions, hex, versions};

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
    bytes: u64,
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
        // Asked again once the photos are ready to be stored, but by then the work would be done in vain.
        if version.kind == Kind::Images && images::must_wait(&version).await? {
            job.release(1.minutes());
            return Ok(());
        }

        let attempt = scratch::Attempt {
            version_id: version.id,
            id: laravel::str::uuid7(),
        };
        // Space for converting is only known after an earlier attempt.
        let bytes = version.size_bytes.saturating_add(version.convert_bytes.unwrap_or(0));
        let space = scratch.reserve(attempt, bytes).await?;
        let outcome = match has_space(&version, space).await {
            Ok(true) => convert_until_deleted(version, attempt, &files, &scratch).await,
            Ok(false) => Ok(Outcome::Later(10)),
            Err(error) => Err(error),
        };
        // The queue gives a job to another worker when this one was silent for a minute. That is nobody's error.
        let is_taken_over = space == Space::Reserved && !scratch.is_current(attempt).await?;
        match scratch.end(attempt).await {
            Ok(true) => {}
            // The hourly clean-up tries again.
            Ok(false) => tracing::warn!(version = %attempt.version_id, "the converter does not stop"),
            Err(error) => laravel::report(error),
        }

        if deletions::is_deleted(attempt.version_id).await? {
            // This worker may have stored the map after all files of the version were removed.
            return deletions::remove_files(&files, attempt.version_id).await;
        }

        match outcome {
            _ if is_taken_over => tracing::warn!(version = %attempt.version_id, "another worker has taken over"),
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
        // The hourly clean-up tries again.
        images::clean_up(Some(id)).await.unwrap_or_else(laravel::report);

        Ok(())
    }
}

/// Converts, and gives up when the version is deleted, so that this does not go on for hours.
async fn convert_until_deleted(
    version: DatasetVersion,
    attempt: scratch::Attempt,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<Outcome> {
    let mut converting = pin!(convert(version, attempt, files, scratch));
    loop {
        tokio::select! {
            outcome = &mut converting => return outcome,
            () = task::sleep(5.seconds()) => {}
        }
        // Not inside `select!`, which would break the query off when the conversion ends first. A database that does
        // not answer now is no reason to give up a conversion.
        if matches!(deletions::is_deleted(attempt.version_id).await, Ok(true)) {
            return Ok(Outcome::Done);
        }
    }
}

/// Tells the owner when a conversion has to wait for space, and when it no longer has to.
async fn has_space(version: &DatasetVersion, space: Space) -> laravel::Result<bool> {
    let reason = match space {
        Space::TooSmall => return Err(refused("This file needs more disk space than the server has")),
        Space::Short => Some("Waiting for disk space"),
        Space::Reserved => None,
    };
    let id = version.id;
    db::query!("UPDATE dataset_versions SET failure_reason = {reason} WHERE id = {id} AND status = 'converting'")
        .update()
        .await?;

    Ok(space == Space::Reserved)
}

async fn convert(
    version: DatasetVersion,
    attempt: scratch::Attempt,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<Outcome> {
    // Shorter than the job may take, so that there is time to clean up.
    let end: Timestamp = laravel::now().plus(23.hours()).into();
    // The converter reads the original by its ending, and is told the format where the kind does not say it.
    let (extension, format) = match version.kind {
        // Stored as `source.photos.zip`, but the converter reads `source.zip`.
        Kind::Images => ("zip", None),
        _ => {
            // The name was checked when the upload began.
            let (_, extension) = kind_of(DatasetKind::Data, &version.original_name)
                .ok_or_else(|| laravel::Error::msg("a version has a name that no upload can have"))?;
            let format = match extension {
                "tif" | "gpkg" => None,
                "zip" => Some("shapefile"),
                other => Some(other),
            };
            (extension, format)
        }
    };
    fetch(&version, extension, attempt, files, scratch).await?;
    let mut order = json!({ "kind": version.kind });
    if let Some(format) = format {
        order["format"] = json!(format);
    }
    scratch.write(attempt, "job.json", &order.to_string())?;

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
        let needed = i64::try_from(bytes.saturating_mul(2)).unwrap_or(i64::MAX);
        let id = version.id;
        db::query!("UPDATE dataset_versions SET convert_bytes = {needed} WHERE id = {id} AND status = 'converting'")
            .update()
            .await?;
        let bytes = version.size_bytes.saturating_add(needed);
        let space = scratch.reserve_more(attempt, bytes).await?;
        if !has_space(&version, space).await? {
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
    if version.kind == Kind::Images {
        return Ok(match images::import(&version, attempt, meta, files, scratch).await? {
            Imported::Stored | Imported::NotWanted => Outcome::Done,
            Imported::MustWait => Outcome::Later(1),
            Imported::Unusable => return Err(refused("This archive could not be read")),
        });
    }
    store(version, attempt, meta, files, scratch).await?;

    Ok(Outcome::Done)
}

/// Copies the original to the converter, and keeps its checksum.
async fn fetch(
    version: &DatasetVersion,
    extension: &str,
    attempt: scratch::Attempt,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<()> {
    let folder = scratch.folder(attempt).join("source");
    fs::create_dir_all(&folder)?;
    let mut file = tokio::fs::File::create(folder.join(format!("source.{extension}"))).await?;

    let mut hash = Sha256::new();
    let mut original = pin!(files.read_whole(&version.original_key, version.size_bytes.unsigned_abs()));
    while let Some(chunk) = original.next().await {
        let chunk = chunk?;
        hash.update(&chunk);
        file.write_all(&chunk).await?;
    }
    file.flush().await?;

    let (id, checksum) = (version.id, hex(hash.finalize()));
    db::query!("UPDATE dataset_versions SET checksum = {checksum} WHERE id = {id} AND status = 'converting'")
        .update()
        .await?;

    Ok(())
}

/// Keeps the converter's output, and with that ends the conversion.
async fn store(
    version: DatasetVersion,
    attempt: scratch::Attempt,
    mut value: Value,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<()> {
    let work = scratch.folder(attempt).join("work");
    let output = work.join(version.derived_name());
    let meta = Meta::read(version.kind, &value);
    // A vector map has a table for each of its layers.
    let tables: Vec<PathBuf> = match &meta {
        Ok(Meta::Vector(meta)) => (0..meta.layers.len())
            .map(|number| work.join(table_name(number)))
            .collect(),
        _ => Vec::new(),
    };
    // The converter checks all of them too. But what opened the file may have been taken over by it.
    let is_file = |path: &PathBuf| fs::symlink_metadata(path).is_ok_and(|about| about.is_file());
    let are_files = is_file(&output) && tables.iter().all(is_file);
    let meta = match meta {
        Ok(meta) if are_files => meta,
        result => {
            tracing::warn!(version = %version.id, are_files, error = ?result.err(), "the converter gave a result that cannot be used");
            return Err(refused("This file could not be turned into a map"));
        }
    };

    // Another worker may have taken over, or may even have finished. A version never changes once it is ready.
    let status = DatasetVersion::find(version.id).await?.map(|version| version.status);
    if status != Some(Status::Converting) || !scratch.is_current(attempt).await? {
        return Ok(());
    }
    for (number, table) in tables.iter().enumerate() {
        files.store_file(&version.table_key(number), table).await?;
    }
    files.store_file(&version.derived_key(), &output).await?;
    if version.kind == Kind::Vector {
        value["tables"] = json!(tables.len());
    }
    let mut derived_bytes = i64::try_from(fs::metadata(&output)?.len())?;
    for table in &tables {
        derived_bytes = derived_bytes.saturating_add(i64::try_from(fs::metadata(table)?.len())?);
    }

    let [west, south, east, north] = meta.extent().bounds;
    let id = version.id;
    let now: Timestamp = laravel::now().into();
    db::transaction(async |_| {
        let released_at = versions::release_date(&version).await?;
        db::query!(
            "UPDATE dataset_versions
             SET status = 'ready', meta = {value}, derived_bytes = {derived_bytes}, failure_reason = NULL,
                 updated_at = {now}, released_at = {released_at},
                 footprint = ST_MakeEnvelope({west}, {south}, {east}, {north}, 4326)
             WHERE id = {id} AND status = 'converting'"
        )
        .update()
        .await
    })
    .await?;

    Ok(())
}

fn refused(reason: impl Into<String>) -> laravel::Error {
    Refused(reason.into()).into()
}
