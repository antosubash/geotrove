//! Covers the faces and number plates in the photos of a collection.
//!
//! A photo is `cleaned` only once the covered copies are stored and a run says which models looked at it. Until then it
//! stays `waiting`, whatever goes wrong.

use std::fs;
use std::path::Path;

use laravel::db;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::jobs::{CoverPhotos, cover_photos};
use crate::models::{Image, ImageSize, ImageState, Status};
use crate::services::converter::{self, Ended};
use crate::services::images::{has_plain_files, lock_status};
use crate::services::large_files::LargeFiles;
use crate::services::lost_jobs;
use crate::services::scratch::{Attempt, Scratch, Space};

/// How many photos go to the converter at once. Each batch is stored before the next one, so this is also how much work
/// is lost when the worker is stopped.
const BATCH: u64 = 10;

/// How long the converter may take for one batch, in seconds. It needs seconds for a photo, not minutes.
const TIME_LIMIT: u32 = 60 * 60;

const MOST_AREAS: usize = 1000;

/// How often a photo is tried, over about three days.
const MOST_TRIES: i32 = 8;

pub enum Covered {
    /// No photo waits any more.
    All,
    Some,
    /// Try again in this many minutes, because of something that is nobody's fault.
    Later(i64),
    /// Another worker has taken over.
    NotWanted,
}

/// The converter's answer, as the plan describes it.
#[derive(Deserialize)]
struct Answer {
    models: Vec<Model>,
    photos: Vec<Photo>,
}

#[derive(Serialize, Deserialize)]
struct Model {
    name: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Photo {
    Covered {
        folder: String,
        areas: Vec<Area>,
        unsure: Vec<Unsure>,
    },
    Failed {
        reason: String,
    },
}

/// Left, top, right and bottom, from 0 to 1.
type Edges = [f64; 4];

#[derive(Serialize, Deserialize)]
struct Area {
    edges: Edges,
    shows: Shows,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Shows {
    Face,
    Plate,
}

#[derive(Serialize, Deserialize)]
struct Unsure {
    edges: Edges,
    reason: Reason,
}

/// Why a person should look at this place first.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    /// It is covered, but may be neither a face nor a plate.
    LowScore,
    PersonWithoutFace,
    VehicleWithoutPlate,
    SmallFace,
    /// At the edge of the photo.
    CutOffFace,
    /// Not covered, because it is hardly ever a face or a plate.
    TooLarge,
}

impl Answer {
    /// Without models, nobody has looked, and the photos would count as covered all the same.
    fn is_usable(&self, work: &Path, asked: usize) -> bool {
        !self.models.is_empty() && self.photos.len() == asked && self.photos.iter().all(|photo| photo.is_usable(work))
    }
}

impl Photo {
    fn is_usable(&self, work: &Path) -> bool {
        let is_inside = |&[left, top, right, bottom]: &Edges| {
            0.0 <= left && left < right && right <= 1.0 && 0.0 <= top && top < bottom && bottom <= 1.0
        };
        match self {
            Self::Covered { folder, areas, unsure } => {
                // A crowd can have several doubts for each face, and one of them may be a place that is not covered. So
                // their number has no limit but the size of the answer.
                areas.len() <= MOST_AREAS
                    && areas.iter().all(|area| is_inside(&area.edges))
                    && unsure.iter().all(|place| is_inside(&place.edges))
                    && has_plain_files(work, folder, ImageSize::ALL.map(ImageSize::file_name))
            }
            Self::Failed { reason } => !reason.contains('\0'),
        }
    }
}

/// Covers the next photos of a version that wait for it.
///
/// Trouble with one photo must not keep the others. So a batch that ends badly is tried again photo by photo, after all
/// others, and a photo that ends badly on its own waits longer each time.
pub async fn cover_next(version_id: Uuid, files: &LargeFiles, scratch: &Scratch) -> laravel::Result<Covered> {
    let now: Timestamp = laravel::now().into();
    let is_due = Image::cover_after.is_null() | Image::cover_after.le(now);
    let mut photos = Image::query()
        .filter(Image::version_id.eq(version_id) & waits() & is_due)
        .order_by(Image::cover_tries.asc())
        .order_by(Image::id.asc())
        .limit(BATCH)
        .get()
        .await?;
    let Some(first) = photos.first() else {
        return Ok(Covered::All);
    };
    if first.cover_tries > 0 {
        photos.truncate(1);
    } else {
        photos.retain(|photo| photo.cover_tries == 0);
    }

    match (cover(version_id, &photos, files, scratch).await, &photos[..]) {
        (Ok(Batch::Ended(covered)), _) => return Ok(covered),
        (Ok(Batch::Refused(reason)), [photo]) => fail(version_id, photo, &reason).await?,
        (Err(error), [photo]) => {
            laravel::report(error);
            try_later(version_id, photo).await?;
        }
        (Ok(Batch::Refused(_)), photos) => try_alone(photos).await?,
        (Err(error), photos) => {
            laravel::report(error);
            try_alone(photos).await?;
        }
    }

    Ok(Covered::Some)
}

fn waits() -> db::Condition {
    Image::state.eq(ImageState::Waiting) & Image::current_run_id.is_not_null()
}

async fn try_alone(photos: &[Image]) -> laravel::Result<()> {
    // One row at a time, because whoever deletes the collection or changes its licence locks the rows in another order.
    for photo in photos {
        let id = photo.id;
        db::query!("UPDATE images SET cover_tries = greatest(cover_tries, 1) WHERE id = {id}")
            .update()
            .await?;
    }

    Ok(())
}

/// The error may be about the server and not about the photo, so this gives up only after days: the waits are 1, 2, 4, 8,
/// 16 and then 24 hours.
async fn try_later(version_id: Uuid, photo: &Image) -> laravel::Result<()> {
    if photo.cover_tries >= MOST_TRIES {
        return fail(version_id, photo, "It ended in an error each time").await;
    }
    let hours = (1_i64 << (photo.cover_tries - 1).clamp(0, 5)).min(24);
    let (id, after): (Uuid, Timestamp) = (photo.id, laravel::now().plus(hours.hours()).into());
    db::query!("UPDATE images SET cover_tries = cover_tries + 1, cover_after = {after} WHERE id = {id}")
        .update()
        .await?;

    Ok(())
}

enum Batch {
    Ended(Covered),
    /// All photos together are too much for the converter, for this reason.
    Refused(String),
}

async fn cover(version_id: Uuid, photos: &[Image], files: &LargeFiles, scratch: &Scratch) -> laravel::Result<Batch> {
    let attempt = Attempt::of(version_id);
    let mut sources = Vec::new();
    for photo in photos {
        let run_id = photo.current_run_id.unwrap_or_default();
        let key = Image::copy_key(version_id, photo.id, run_id, ImageSize::Full);
        let Some(size) = files.size(&key).await? else {
            // The version was deleted in the meantime, or the storage has lost a file.
            return Err(laravel::Error::msg(format!("{key} is missing in the storage")));
        };
        sources.push((key, size));
    }
    let bytes = i64::try_from(sources.iter().map(|(_, size)| size).sum::<u64>())?;
    match scratch.reserve(attempt, bytes).await? {
        Space::Reserved => {}
        space => return Ok(without(space)),
    }

    let result = cover_within(attempt, photos, &sources, bytes, files, scratch).await;
    let is_taken_over = !scratch.is_current(attempt).await?;
    match scratch.end(attempt).await {
        Ok(true) => {}
        // The hourly clean-up tries again.
        Ok(false) => tracing::warn!(version = %version_id, "the converter does not stop"),
        Err(error) => laravel::report(error),
    }
    if is_taken_over {
        tracing::warn!(version = %version_id, "another worker has taken over");
        return Ok(Batch::Ended(Covered::NotWanted));
    }

    result
}

fn without(space: Space) -> Batch {
    match space {
        Space::TooSmall => Batch::Refused("It needs more disk space than the server has".to_owned()),
        Space::Short | Space::Reserved => Batch::Ended(Covered::Later(10)),
    }
}

async fn cover_within(
    attempt: Attempt,
    photos: &[Image],
    sources: &[(String, u64)],
    bytes: i64,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<Batch> {
    let folder = scratch.folder(attempt);
    fs::create_dir_all(folder.join("source"))?;
    for (number, (key, size)) in sources.iter().enumerate() {
        files
            .fetch_file(key, *size, &folder.join(format!("source/{number}.jpg")))
            .await?;
    }
    let order = json!({
        "kind": "cover",
        "photos": vec![json!({ "find": true, "areas": [] }); photos.len()],
        "time_limit": TIME_LIMIT,
    });
    // Later than the converter's own limit, so that it gets to say why.
    let end: Timestamp = laravel::now().plus(i64::from(TIME_LIMIT * 2).seconds()).into();
    let meta = match converter::run(scratch, attempt, &order, bytes, end, async |_| Ok(())).await? {
        Ended::Converted(meta) => meta,
        Ended::Refused(reason) => return Ok(Batch::Refused(reason)),
        Ended::TooLong => return Ok(Batch::Refused("It takes too long".to_owned())),
        Ended::Absent => return Ok(Batch::Ended(Covered::Later(1))),
        Ended::NoSpace(space) => return Ok(without(space)),
    };

    let work = folder.join("work");
    let answer = Answer::deserialize(meta)?;
    if !answer.is_usable(&work, photos.len()) {
        return Err(laravel::Error::msg(
            "the converter gave covered photos that cannot be used",
        ));
    }
    let models = serde_json::to_value(&answer.models)?;
    for (image, photo) in photos.iter().zip(&answer.photos) {
        match photo {
            Photo::Covered { folder, areas, unsure } => {
                let run = Run {
                    id: laravel::str::uuid7(),
                    models: &models,
                    areas: serde_json::to_value(areas)?,
                    unsure: serde_json::to_value(unsure)?,
                };
                if !store(image, &run, &work.join(folder), attempt, files, scratch).await? {
                    // Someone else has changed or deleted it. The others may still wait.
                    remove_run(image.version_id, image.id, run.id, files).await?;
                }
            }
            Photo::Failed { reason } => fail(attempt.version_id, image, reason).await?,
        }
    }

    Ok(Batch::Ended(Covered::Some))
}

struct Run<'a> {
    id: Uuid,
    models: &'a Value,
    areas: Value,
    unsure: Value,
}

/// Stores the covered copies and shows them in place of the old ones. Returns false if the photo is no longer as it was
/// when its copy went to the converter.
async fn store(
    image: &Image,
    run: &Run<'_>,
    folder: &Path,
    attempt: Attempt,
    files: &LargeFiles,
    scratch: &Scratch,
) -> laravel::Result<bool> {
    let (id, run_id, now): (Uuid, Uuid, Timestamp) = (image.id, run.id, laravel::now().into());
    let (models, areas, unsure) = (run.models, &run.areas, &run.unsure);
    // The row comes before the files, so that the clean-up finds whatever a crash leaves in the storage.
    let is_wanted = db::transaction(async |_| {
        if !still_waits(image, attempt, scratch).await? {
            return Ok(false);
        }
        db::query!(
            "INSERT INTO image_runs (id, image_id, models, areas, unsure, created_at)
             VALUES ({run_id}, {id}, {models}, {areas}, {unsure}, {now})"
        )
        .insert()
        .await?;
        Ok(true)
    })
    .await?;
    if !is_wanted {
        return Ok(false);
    }

    let mut more_bytes = 0;
    for size in ImageSize::ALL {
        let path = folder.join(size.file_name());
        let old = Image::copy_key(image.version_id, id, image.current_run_id.unwrap_or_default(), size);
        more_bytes += i64::try_from(fs::metadata(&path)?.len())?;
        more_bytes -= i64::try_from(files.size(&old).await?.unwrap_or(0))?;
        files
            .store_file(&Image::copy_key(image.version_id, id, run_id, size), &path)
            .await?;
    }

    db::transaction(async |_| {
        if !still_waits(image, attempt, scratch).await? {
            return Ok(false);
        }
        let (version_id, now): (Uuid, Timestamp) = (image.version_id, laravel::now().into());
        db::query!(
            "UPDATE images SET current_run_id = {run_id}, state = 'cleaned', updated_at = {now} WHERE id = {id}"
        )
        .update()
        .await?;
        db::query!(
            "UPDATE dataset_versions SET derived_bytes = greatest(coalesce(derived_bytes, 0) + {more_bytes}, 0)
             WHERE id = {version_id}"
        )
        .update()
        .await?;
        Ok(true)
    })
    .await
}

/// Locks the version, as everyone does who changes its photos, and looks whether this worker may still change this one.
async fn still_waits(image: &Image, attempt: Attempt, scratch: &Scratch) -> laravel::Result<bool> {
    if lock_status(image.version_id).await? != Some(Status::Ready) || !scratch.is_current(attempt).await? {
        return Ok(false);
    }

    waits_as_before(image).await
}

async fn waits_as_before(image: &Image) -> laravel::Result<bool> {
    let now = Image::find(image.id).await?;

    Ok(now.is_some_and(|now| now.state == ImageState::Waiting && now.current_run_id == image.current_run_id))
}

/// Gives up a photo that the converter cannot cover. It never counts as covered.
async fn fail(version_id: Uuid, image: &Image, reason: &str) -> laravel::Result<()> {
    let reason = format!("Faces and number plates could not be covered. {reason}.");
    db::transaction(async |_| {
        lock_status(version_id).await?;
        if waits_as_before(image).await? {
            let (id, now): (Uuid, Timestamp) = (image.id, laravel::now().into());
            db::query!(
                "UPDATE images SET state = 'failed', failure_reason = {reason}, updated_at = {now} WHERE id = {id}"
            )
            .update()
            .await?;
        }
        Ok(())
    })
    .await
}

/// Removes the copies of a run that is not shown, and then its row. In this order, or a crash would leave files that
/// nobody finds.
async fn remove_run(version_id: Uuid, image_id: Uuid, run_id: Uuid, files: &LargeFiles) -> laravel::Result<()> {
    files
        .remove_folder(&format!("{}/{run_id}", Image::folder(version_id, image_id)))
        .await?;
    db::query!("DELETE FROM image_runs WHERE id = {run_id}")
        .delete()
        .await?;

    Ok(())
}

/// Removes the copies that covered ones have replaced, and those of runs that never ended.
///
/// Not at once, because a backup that has begun still needs the copies that its dump of the database names. Nobody can
/// open them in the meantime, not even the owner.
pub async fn remove_replaced(files: &LargeFiles) -> laravel::Result<()> {
    let before: Timestamp = laravel::now().minus(1.days()).into();
    let runs = db::query!(
        "SELECT images.version_id, images.id AS image_id, old.id AS run_id
         FROM image_runs old
         JOIN images ON images.id = old.image_id
         LEFT JOIN image_runs shown ON shown.id = images.current_run_id
         WHERE old.id IS DISTINCT FROM images.current_run_id
           AND old.created_at < {before} AND (shown.created_at IS NULL OR shown.created_at < {before})"
    )
    .select()
    .await?;
    for run in runs {
        let (version_id, image_id, run_id) = (
            run.try_get("version_id")?,
            run.try_get("image_id")?,
            run.try_get("run_id")?,
        );
        // Trouble with one must not keep the others.
        if let Err(error) = remove_run(version_id, image_id, run_id, files).await {
            laravel::report(error);
        }
    }

    Ok(())
}

/// Sends a new job for each archive with photos that wait for one in vain. Returns how many.
pub async fn send_again() -> laravel::Result<usize> {
    // Whoever has just stored an archive may be about to send its job.
    let before: Timestamp = laravel::now().minus(10.minutes()).into();
    let now: Timestamp = laravel::now().into();
    let versions = db::query!(
        "SELECT id FROM dataset_versions
         WHERE kind = 'images' AND status = 'ready' AND updated_at < {before}
           AND EXISTS (SELECT 1 FROM images WHERE version_id = dataset_versions.id AND state = 'waiting'
                                              AND current_run_id IS NOT NULL
                                              AND (cover_after IS NULL OR cover_after <= {now}))"
    )
    .select()
    .await?;
    let ids: Vec<Uuid> = versions
        .iter()
        .map(|version| version.try_get("id"))
        .collect::<Result<_, _>>()?;
    let lost = lost_jobs::without_job(ids, cover_photos::NAME).await?;
    for &version_id in &lost {
        CoverPhotos { version_id }.dispatch().await?;
    }

    Ok(lost.len())
}
