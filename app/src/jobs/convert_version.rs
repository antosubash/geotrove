use std::fs;
use std::path::PathBuf;
use std::pin::pin;

use laravel::container::Inject;
use laravel::prelude::*;
use laravel::queue::{Attempt, IntoMiddleware, Queueable, job};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{db, task};
use serde_json::{Value, json};

use crate::jobs::{CoverPhotos, TellAboutFile};
use crate::models::meta::RasterMeta;
use crate::models::{
    DatasetKind, DatasetVersion, Kind, Meta, PointsFrom, Status, features_name, features_rows_name, table_name,
};
use crate::services::converter::{self, Ended};
use crate::services::fair_queue::{self, Work, then_the_next};
use crate::services::images::{self, Imported};
use crate::services::large_files::LargeFiles;
use crate::services::scratch::{self, Scratch, Space};
use crate::services::uploads::kind_of;
use crate::services::{conversions, deletions, versions};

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

    fn middleware(&self) -> impl IntoMiddleware {
        then_the_next(Work::Convert, self.version_id)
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

        let kind = version.kind;
        let attempt = scratch::Attempt::of(version.id);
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
            Ok(Outcome::Done) if kind == Kind::Images => {
                // Not before this attempt has ended, because the new job ends all others. If it gets lost, the hourly
                // clean-up sends it again.
                let version_id = attempt.version_id;
                CoverPhotos { version_id }.dispatch().await?;
            }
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
        let failed = db::query!(
            "UPDATE dataset_versions SET status = 'failed', failure_reason = {reason}, updated_at = {now}
             WHERE id = {id} AND status = 'converting'"
        )
        .update()
        .await?;
        if failed > 0 {
            // An attempt that stopped halfway may have stored some of its maps.
            match laravel::resolve::<LargeFiles>().await {
                Ok(files) => {
                    let removed = conversions::remove_maps_if_failed(&files, id, None).await;
                    removed.map(drop).unwrap_or_else(laravel::report);
                }
                Err(error) => laravel::report(error),
            }
            TellAboutFile { version_id: id }.dispatch().await?;
        }
        fair_queue::when_ended(Work::Convert, id).await;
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
                "nc" => Some("netcdf"),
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
    if let Some(chosen) = version.columns_to_choose().and_then(|from| from.chosen) {
        order["coordinates"] = json!(chosen);
    }
    // A file that our own reader opens may be a table without places.
    if matches!(extension, "csv" | "parquet") {
        order["or_table"] = json!(true);
    }
    let id = version.id;
    let announced = async |needed: i64| {
        db::query!("UPDATE dataset_versions SET convert_bytes = {needed} WHERE id = {id} AND status = 'converting'")
            .update()
            .await?;
        Ok(())
    };
    let meta = match converter::run(scratch, attempt, &order, version.size_bytes, end, announced).await? {
        Ended::Converted(meta) => meta,
        Ended::Refused(reason) => return Err(refused(reason)),
        Ended::Unplaced(reason, columns) => {
            keep_columns(&version, columns).await?;
            return Err(refused(reason));
        }
        Ended::TooLong => return Err(refused("This file takes too long to convert")),
        Ended::Absent => return Ok(Outcome::Later(1)),
        Ended::NoSpace(space) => {
            has_space(&version, space).await?;
            return Ok(Outcome::Later(10));
        }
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

/// Keeps what the owner can choose from, and what they chose before.
async fn keep_columns(version: &DatasetVersion, columns: Vec<String>) -> laravel::Result<()> {
    let chosen = version.columns_to_choose().and_then(|from| from.chosen);
    let points_from = serde_json::to_value(PointsFrom { columns, chosen })?;
    let id = version.id;
    db::query!("UPDATE dataset_versions SET points_from = {points_from} WHERE id = {id} AND status = 'converting'")
        .update()
        .await?;

    Ok(())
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
    let size = version.size_bytes.unsigned_abs();
    let copy = folder.join(format!("source.{extension}"));
    let checksum = files.fetch_file(&version.original_key, size, &copy).await?;

    let id = version.id;
    db::query!("UPDATE dataset_versions SET checksum = {checksum} WHERE id = {id} AND status = 'converting'")
        .update()
        .await?;

    Ok(())
}

/// Keeps the converter's output, and with that ends the conversion.
async fn store(
    mut version: DatasetVersion,
    attempt: scratch::Attempt,
    mut value: Value,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<()> {
    let work = scratch.folder(attempt).join("work");
    // A zip was taken for a shapefile. The converter says what it found if it holds something else.
    let found = value.as_object_mut().and_then(|facts| facts.remove("kind"));
    let is_zip = version.original_name.to_ascii_lowercase().ends_with(".zip");
    if is_zip && found.as_ref().and_then(Value::as_str) == Some("raster") {
        version.kind = Kind::Raster;
    }
    // A table has no places. Only a file that our own reader opens can be one.
    let name = version.original_name.to_ascii_lowercase();
    let may_be_table = [".csv", ".parquet", ".xlsx", ".ods"]
        .iter()
        .any(|ending| name.ends_with(ending));
    if may_be_table && found.as_ref().and_then(Value::as_str) == Some("table") {
        version.kind = Kind::Table;
    }
    let meta = Meta::read(version.kind, &value);
    // A NetCDF file has a map for each variable and time step.
    let maps: Vec<String> = match &meta {
        Ok(Meta::Raster(meta)) => meta.map_names(),
        Ok(Meta::Table(_)) => Vec::new(),
        _ => vec![version.derived_name().to_owned()],
    };
    let outputs: Vec<PathBuf> = maps.iter().map(|name| work.join(name)).collect();
    // Beside its map, a vector version has a table and its shapes for each layer.
    let layers = match &meta {
        Ok(Meta::Vector(meta)) => meta.layers.len(),
        _ => 0,
    };
    // A table has only its tables.
    let tables = match &meta {
        Ok(Meta::Table(meta)) => meta.layers.len(),
        _ => 0,
    };
    let beside: Vec<(PathBuf, String)> = (0..layers)
        .flat_map(|number| {
            [
                (table_name(number), version.table_key(number)),
                (features_name(number), version.features_key(number)),
                (features_rows_name(number), version.features_rows_key(number)),
            ]
        })
        .chain((0..tables).map(|number| (table_name(number), version.table_key(number))))
        .map(|(name, key)| (work.join(name), key))
        .collect();
    // The converter checks all of them too. But what opened the file may have been taken over by it.
    let is_file = |path: &PathBuf| fs::symlink_metadata(path).is_ok_and(|about| about.is_file());
    let are_files = outputs.iter().all(is_file) && beside.iter().all(|(path, _)| is_file(path));
    let meta = match meta {
        Ok(meta) if are_files => meta,
        result => {
            tracing::warn!(version = %version.id, are_files, error = ?result.err(), "the converter gave a result that cannot be used");
            return Err(refused("This file could not be converted"));
        }
    };

    // Another worker may have taken over, or may even have finished. A version never changes once it is ready.
    let status = DatasetVersion::find(version.id).await?.map(|version| version.status);
    if status != Some(Status::Converting) || !scratch.is_current(attempt).await? {
        return Ok(());
    }
    for (path, key) in &beside {
        files.store_file(key, path).await?;
    }
    for (name, output) in maps.iter().zip(&outputs) {
        files.store_file(&version.map_key(name), output).await?;
    }
    match &meta {
        Meta::Vector(_) => {
            value["tables"] = json!(layers);
            value["features"] = json!(layers);
        }
        // How many steps each variable has, for the backup, which names each map.
        Meta::Raster(RasterMeta {
            series: Some(series), ..
        }) => {
            value["maps"] = series.variables.iter().map(|variable| variable.times.len()).collect();
        }
        // Or the backup would look for maps that the converter only said there are.
        Meta::Raster(_) => {
            if let Some(facts) = value.as_object_mut() {
                facts.remove("maps");
            }
        }
        Meta::Table(_) => value["tables"] = json!(tables),
    }
    let mut derived_bytes: i64 = 0;
    for path in outputs.iter().chain(beside.iter().map(|(path, _)| path)) {
        derived_bytes = derived_bytes.saturating_add(i64::try_from(fs::metadata(path)?.len())?);
    }

    // Without places there is no footprint: `ST_MakeEnvelope` of nothing is nothing.
    let [west, south, east, north] = match meta.extent() {
        Some(extent) => extent.bounds.map(Some),
        None => [None; 4],
    };
    // The columns of a table may be places after all, under other names. They are not one of its facts.
    let columns = value.as_object_mut().and_then(|facts| facts.remove("columns"));
    let points_from = match &meta {
        Meta::Table(_) => columns
            .and_then(|columns| serde_json::from_value::<Vec<String>>(columns).ok())
            .filter(|columns| columns.len() >= 2)
            .map(|columns| serde_json::to_value(PointsFrom { columns, chosen: None }))
            .transpose()?,
        _ => version.points_from.clone(),
    };
    let (id, kind) = (version.id, version.kind);
    let now: Timestamp = laravel::now().into();
    db::transaction(async |_| {
        let released_at = versions::release_date(&version).await?;
        let stored = db::query!(
            "UPDATE dataset_versions
             SET status = 'ready', kind = {kind}, meta = {value}, derived_bytes = {derived_bytes}, failure_reason = NULL,
                 updated_at = {now}, released_at = {released_at}, points_from = {points_from},
                 footprint = ST_MakeEnvelope({west}, {south}, {east}, {north}, 4326)
             WHERE id = {id} AND status = 'converting'"
        )
        .update()
        .await?;
        if stored > 0 {
            TellAboutFile { version_id: id }.dispatch().await?;
        }

        Ok(())
    })
    .await
}

fn refused(reason: impl Into<String>) -> laravel::Error {
    Refused(reason.into()).into()
}
