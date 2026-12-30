//! What happens to a version while its original is being uploaded.

use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{db, lang, storage};

use crate::models::{Dataset, DatasetKind, DatasetVersion, Kind, Status};
use crate::policies::Visitor;
use crate::services::fair_queue::{self, Work};
use crate::services::large_files::{self, LargeFiles, Part};
use crate::services::storage_use;

/// The kind of data and the file extension to store it under, or `None` for a file that such a dataset does not take.
pub fn kind_of(dataset: DatasetKind, name: &str) -> Option<(Kind, &'static str)> {
    let (_, extension) = name.rsplit_once('.')?;

    match (dataset, extension.to_ascii_lowercase().as_str()) {
        (DatasetKind::Data, "tif" | "tiff") => Some((Kind::Raster, "tif")),
        (DatasetKind::Data, "nc") => Some((Kind::Raster, "nc")),
        (DatasetKind::Data, "gpkg") => Some((Kind::Vector, "gpkg")),
        // A zipped Shapefile. The converter refuses an archive without one.
        (DatasetKind::Data, "zip") => Some((Kind::Vector, "zip")),
        (DatasetKind::Data, "geojson" | "json") => Some((Kind::Vector, "geojson")),
        (DatasetKind::Data, "csv") => Some((Kind::Vector, "csv")),
        (DatasetKind::Data, "parquet") => Some((Kind::Vector, "parquet")),
        // Each sheet becomes a table, never a map.
        (DatasetKind::Data, "xlsx") => Some((Kind::Vector, "xlsx")),
        (DatasetKind::Data, "ods") => Some((Kind::Vector, "ods")),
        // The backup leaves files of this name out, because they are deleted soon and must not come back.
        (DatasetKind::Images, "zip") => Some((Kind::Images, "photos.zip")),
        _ => None,
    }
}

/// A file that someone wants to upload.
pub struct Announced<'a> {
    pub name: &'a str,
    pub size: i64,
    pub change_note: Option<&'a str>,
    /// Whether an assistant announced it, so that a person may have to release it.
    pub needs_release: bool,
}

/// Adds the next version of a dataset and opens its upload.
pub async fn start(
    files: &LargeFiles,
    visitor: &Visitor,
    dataset: &Dataset,
    file: Announced<'_>,
    (kind, extension): (Kind, &str),
) -> laravel::Result<DatasetVersion> {
    let id = laravel::str::uuid7();
    let key = format!("originals/{id}/source.{extension}");

    // The row comes first: it holds the key, so the clean-up finds whatever a crash leaves in the storage.
    let mut version = db::transaction(async |_| {
        // One at a time per dataset, or two uploads could get the same number.
        Dataset::locked_or_404(dataset.id, Dataset::filled_by(visitor)).await?;
        storage_use::make_room(dataset.owner_id, visitor.account(), file.size.unsigned_abs(), "size").await?;
        let last: Option<i32> = DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(dataset.id))
            .max(DatasetVersion::number)
            .await?;

        create!(DatasetVersion {
            id: id,
            dataset_id: dataset.id,
            number: last.unwrap_or(0) + 1,
            kind: kind,
            status: Status::Uploading,
            original_key: &key,
            original_name: file.name,
            size_bytes: file.size,
            change_note: file.change_note,
            needs_release: file.needs_release,
        })
        .await
    })
    .await?;

    match files.start(&key).await {
        Ok(upload_id) => {
            update!(version {
                upload_id: Some(upload_id)
            })
            .await?
        }
        Err(error) => {
            // The storage may have opened the upload although its answer was lost. If this fails too, the row stays.
            files.abort_unfinished(&key).await?;
            version.delete().await?;
            return Err(error);
        }
    }

    Ok(version)
}

/// How many parts the announced size takes.
pub fn part_count(version: &DatasetVersion) -> u64 {
    large_files::part_count(size_of(version))
}

/// The parts that have arrived. Once the whole file is stored, that is all of them.
pub async fn parts(files: &LargeFiles, version: &DatasetVersion) -> laravel::Result<Vec<(u64, u64)>> {
    refuse_import(version)?;
    if version.status == Status::Uploading {
        if let Some(parts) = open_parts(files, version).await? {
            return Ok(parts
                .iter()
                .filter_map(|part| Some((u64::try_from(part.number).ok()?, part.size)))
                .collect());
        }
        if !is_stored(files, version).await? {
            return Err(lost());
        }
    }

    Ok((1..=part_count(version))
        .map(|number| (number, part_size(version, number)))
        .collect())
}

/// Joins the parts and sends the file to be converted. Every step may be repeated after a lost answer.
///
/// `by` is whoever asks, and nobody for the clean-up. Joining takes a while, so their right counts again at the end.
pub async fn complete(files: &LargeFiles, by: Option<&Visitor>, version: &DatasetVersion) -> laravel::Result<()> {
    refuse_import(version)?;
    if version.status == Status::Uploading && !is_stored(files, version).await? {
        let joined = join(files, version).await;
        // Another request may have joined them in the meantime.
        if joined.is_err() && !is_stored(files, version).await? {
            return joined;
        }
    }

    // Their account or token may have ended too.
    let by = match by {
        Some(visitor) => Some(visitor.reload().await?),
        None => None,
    };
    let status = db::transaction(async |_| {
        let Some(mut version) = locked_for(by.as_ref(), version).await? else {
            return Ok(None);
        };
        if version.status == Status::Uploading {
            update!(version {
                status: Status::Converting,
                upload_id: None
            })
            .await?;
        }
        // Also when it was converting already, in case the app stopped before it could send the job. The queue takes
        // only one per version.
        if version.status == Status::Converting {
            fair_queue::send_after_commit(Work::Convert, version.id).await?;
        }
        Ok(Some(version.status))
    })
    .await?;

    if status.is_none() {
        // Given up while the parts were being joined, so nothing refers to the file any more.
        storage::disk("s3")?.delete(&version.original_key).await?;
        return Err(laravel::abort(404));
    }

    Ok(())
}

/// The uploads of a dataset that are still running or were left.
pub async fn unfinished(dataset_id: Uuid) -> laravel::Result<Vec<DatasetVersion>> {
    DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset_id) & DatasetVersion::status.eq(Status::Uploading))
        .order_by(DatasetVersion::number.asc())
        .get()
        .await
}

/// Removes an unfinished upload with everything that has arrived. Returns false if it had finished. `by` is as for
/// `complete`.
pub async fn give_up(files: &LargeFiles, by: Option<&Visitor>, version: &DatasetVersion) -> laravel::Result<bool> {
    db::transaction(async |_| {
        // The lock makes `complete` wait, so it cannot send a file on that is being removed.
        let Some(version) = locked_for(by, version)
            .await?
            .filter(|version| version.status == Status::Uploading)
        else {
            return Ok(false);
        };
        files.abort_unfinished(&version.original_key).await?;
        storage::disk("s3")?.delete(&version.original_key).await?;
        version.delete().await?;

        Ok(true)
    })
    .await
}

/// Gives up every upload that has received nothing since `before`. Returns how many.
pub async fn give_up_abandoned(files: &LargeFiles, before: Timestamp) -> laravel::Result<usize> {
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(Status::Uploading) & DatasetVersion::created_at.lt(before))
        .get()
        .await?;

    let mut removed = 0;
    for version in versions {
        // One upload that cannot be removed must not keep the others.
        match give_up_if_abandoned(files, &version, before).await {
            Ok(true) => removed += 1,
            Ok(false) => {}
            Err(error) => laravel::report(error),
        }
    }

    Ok(removed)
}

async fn give_up_if_abandoned(
    files: &LargeFiles,
    version: &DatasetVersion,
    before: Timestamp,
) -> laravel::Result<bool> {
    let parts = open_parts(files, version).await?;
    if parts.iter().flatten().any(|part| part.stored_at >= before) {
        return Ok(false);
    }
    if parts.is_none() && is_stored(files, version).await? {
        // The whole file arrived and only the last step was lost. Or whoever sent it lost their right meanwhile: every
        // part came while they had it, and the owner could have given the upload up since.
        complete(files, None, version).await?;
        return Ok(false);
    }

    give_up(files, None, version).await
}

async fn join(files: &LargeFiles, version: &DatasetVersion) -> laravel::Result<()> {
    let parts = open_parts(files, version).await?.ok_or_else(lost)?;

    let is_complete = parts.len() as u64 == part_count(version)
        && (1..)
            .zip(&parts)
            .all(|(number, part)| part.number == number && part.size == part_size(version, number as u64));
    if !is_complete {
        return Err(laravel::abort_with(
            409,
            lang::get!("Parts of the file are missing or have the wrong size."),
        ));
    }

    let upload_id = version.upload_id.as_deref().ok_or_else(lost)?;
    files.complete(&version.original_key, upload_id, &parts).await
}

async fn open_parts(files: &LargeFiles, version: &DatasetVersion) -> laravel::Result<Option<Vec<Part>>> {
    match &version.upload_id {
        Some(upload_id) => files.parts(&version.original_key, upload_id).await,
        None => Ok(None),
    }
}

async fn is_stored(files: &LargeFiles, version: &DatasetVersion) -> laravel::Result<bool> {
    Ok(files.size(&version.original_key).await? == Some(size_of(version)))
}

/// Holds the version, if it still exists, once whoever asks may still upload to its dataset.
async fn locked_for(by: Option<&Visitor>, version: &DatasetVersion) -> laravel::Result<Option<DatasetVersion>> {
    // The dataset comes first, as everywhere, or two transactions could wait for each other.
    let allowed = match by {
        Some(visitor) => Dataset::locked_or_404(version.dataset_id, Dataset::filled_by(visitor))
            .await
            .map(drop),
        None => Ok(()),
    };
    let version = locked(version.id).await?;
    // Without a version there is nothing left to protect, and the caller may have to clean up.
    if version.is_some() {
        allowed?;
    }

    Ok(version)
}

pub(super) async fn locked(id: Uuid) -> laravel::Result<Option<DatasetVersion>> {
    DatasetVersion::query()
        .filter(DatasetVersion::id.eq(id))
        .lock_for_update()
        .first()
        .await
}

fn size_of(version: &DatasetVersion) -> u64 {
    // Never negative: `start` gets a size that was checked.
    version.size_bytes.unsigned_abs()
}

pub fn part_size(version: &DatasetVersion, number: u64) -> u64 {
    large_files::part_size(size_of(version), number)
}

/// The answer to a part that comes too late: the file is complete, or the storage no longer has the upload.
pub async fn too_late(files: &LargeFiles, version: &DatasetVersion) -> laravel::Result<laravel::Error> {
    refuse_import(version)?;
    let is_finished = version.status != Status::Uploading || is_stored(files, version).await?;

    Ok(if is_finished { finished() } else { lost() })
}

/// The server fetches this file itself, so nobody uploads it.
pub fn refuse_import(version: &DatasetVersion) -> laravel::Result<()> {
    if version.status == Status::Importing {
        return Err(laravel::abort_with(409, lang::get!("This file is being imported.")));
    }

    Ok(())
}

pub fn finished() -> laravel::Error {
    laravel::abort_with(409, lang::get!("This upload has already finished."))
}

fn lost() -> laravel::Error {
    laravel::abort_with(409, lang::get!("This upload has ended. Start it again."))
}
