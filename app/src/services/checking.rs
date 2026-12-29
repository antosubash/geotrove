//! What a person decides about single photos of a collection: whether the covered copy may be shown, and whether to
//! withhold or delete a photo.
//!
//! Each decision holds the version's lock, as the worker that covers photos does, so neither can overlook what the
//! other has just changed.

use laravel::db::{self, Condition};
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::DateTime;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::jobs::{CoverPhotos, DeletePhotoFiles};
use crate::models::{AccessLog, Action, Dataset, Deed, Details, Image, ImageDeletion, ImageSize, ImageState, User};
use crate::policies::Visitor;
use crate::services::collections;
use crate::services::covering::{Edges, MOST_AREAS};
use crate::services::images::lock_status;
use crate::services::large_files::LargeFiles;
use crate::services::{originals, presentations, reports};

/// How many photos the page gets at once.
const LISTED: u64 = 60;

/// Which photos the page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    /// Those that nobody has decided about yet.
    #[default]
    Open,
    Checked,
    Withheld,
}

impl Show {
    pub fn condition(self) -> Condition {
        match self {
            Self::Open => Image::state.eq(ImageState::Cleaned) & Image::withheld_at.is_null(),
            Self::Checked => Image::state.eq(ImageState::Checked) & Image::withheld_at.is_null(),
            // Not one that waits to be covered: the person who checks sees only covered copies.
            Self::Withheld => is_covered() & Image::withheld_at.is_not_null(),
        }
    }
}

fn is_covered() -> Condition {
    Image::state.is_in([ImageState::Cleaned, ImageState::Checked])
}

fn within(visitor: &Visitor, dataset: &Dataset) -> Condition {
    Image::dataset_id.eq(dataset.id) & Image::visible_to(visitor)
}

/// How many photos there are of each kind.
pub async fn counts(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Value> {
    let count = async |kind: Condition| Image::query().filter(within(visitor, dataset) & kind).count().await;

    Ok(json!({
        "open": count(Show::Open.condition()).await?,
        "checked": count(Show::Checked.condition()).await?,
        "withheld": count(Show::Withheld.condition()).await?,
        "waiting": Image::query()
            .filter(Image::dataset_id.eq(dataset.id) & Image::waiting_for(visitor))
            .count()
            .await?,
    }))
}

#[derive(db::FromRow)]
struct Listed {
    id: Uuid,
    name: String,
    taken_at: Option<DateTime>,
    state: ImageState,
    withheld_at: Option<Timestamp>,
    reported: bool,
    current_run_id: Option<Uuid>,
    unsure: Value,
}

/// The next photos, the most doubtful first: those with something that is not covered, then those with the most doubts.
pub async fn list(visitor: &Visitor, dataset: &Dataset, show: Show, skip: u64) -> laravel::Result<Vec<Value>> {
    let names = collections::shows_names(visitor, dataset).await?;
    let photos: Vec<Listed> = db::table("images")
        .filter(within(visitor, dataset) & show.condition())
        .join("image_runs", db::raw!("image_runs.id = images.current_run_id"))
        .select([
            "images.id",
            "images.name",
            "images.taken_at",
            "images.state",
            "images.withheld_at",
            "images.current_run_id",
            "image_runs.unsure",
        ])
        .add_select([db::raw!(
            "EXISTS (SELECT 1 FROM image_reports WHERE image_reports.image_id = images.id
                                                   AND image_reports.hides AND image_reports.decision IS NULL)"
        )
        .alias("reported")])
        .order_by(db::raw!("image_runs.unsure @> '[{{\"reason\": \"too_large\"}}]'").desc())
        .order_by(db::raw!("jsonb_array_length(image_runs.unsure)").desc())
        .order_by("images.name")
        .order_by("images.id")
        // PostgreSQL counts no further.
        .offset(skip.min(i64::MAX.unsigned_abs()))
        .limit(LISTED)
        .get()
        .await?;

    Ok(photos
        .into_iter()
        .map(|photo| {
            json!({
                "id": photo.id,
                "name": names.then_some(photo.name),
                "taken_at": photo.taken_at,
                "state": photo.state,
                "withheld": photo.withheld_at.is_some(),
                "reported": photo.reported,
                "run": photo.current_run_id,
                "unsure": photo.unsure,
            })
        })
        .collect())
}

/// Says that the copies of this run may be shown. A check never counts for copies that this person has not seen.
pub async fn check(visitor: &Visitor, image: &Image, run_id: Uuid) -> laravel::Result<()> {
    db::transaction(async |_| {
        let (checker, image) = held(image, visitor, Dataset::edited_by(visitor)).await?;
        if image.state == ImageState::Checked && image.current_run_id == Some(run_id) {
            return Ok(());
        }
        if image.state != ImageState::Cleaned || image.current_run_id != Some(run_id) {
            return Err(has_changed());
        }

        let (id, now): (Uuid, Timestamp) = (image.id, laravel::now().into());
        let checked_by = i64::try_from(checker.id)?;
        db::query!("UPDATE image_runs SET checked_by = {checked_by}, checked_at = {now} WHERE id = {run_id}")
            .update()
            .await?;
        db::query!("UPDATE images SET state = 'checked', updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
        Ok(())
    })
    .await
}

/// Sends a photo back to be covered at these places too, or tries one again that failed. It waits from this moment on, so
/// the old copy does not count as checked any more, whatever becomes of the new one.
pub async fn cover_more(visitor: &Visitor, image: &Image, run_id: Uuid, areas: &[Edges]) -> laravel::Result<()> {
    db::transaction(async |_| {
        let (_, image) = held(image, visitor, Dataset::edited_by(visitor)).await?;
        if image.state == ImageState::Waiting || image.current_run_id != Some(run_id) {
            return Err(has_changed());
        }
        if areas.is_empty() && image.state != ImageState::Failed {
            invalid!(areas => lang::get!("Mark at least one place to cover."));
        }
        // Those of an attempt that failed are still to be covered.
        let mut marked: Vec<Edges> = match image.cover_areas {
            Some(marked) => serde_json::from_value(marked)?,
            None => Vec::new(),
        };
        marked.extend(areas);
        if marked.len() > MOST_AREAS {
            invalid!(areas => lang::get!("This photo has too many places to cover. Withhold it instead."));
        }

        let marked = (!marked.is_empty()).then(|| json!(marked));
        let (id, now): (Uuid, Timestamp) = (image.id, laravel::now().into());
        db::query!(
            "UPDATE images SET state = 'waiting', cover_areas = {marked}, cover_tries = 0, cover_after = NULL,
                               failure_reason = NULL, updated_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        // A job that covers other photos of the version already takes this one too. If it has just ended, the hourly
        // clean-up sends another.
        CoverPhotos {
            version_id: image.version_id,
        }
        .dispatch()
        .await?;
        Ok(())
    })
    .await
}

fn has_changed() -> laravel::Error {
    laravel::abort_with(
        409,
        lang::get!("This photo has changed since you opened it. Reload the page and look at it again."),
    )
}

/// Hides a photo from everyone but those who check it, or ends that. It works at any time, also while the photo waits
/// to be covered. Doing it twice changes and records nothing. `allowed` says who may do it to which datasets.
pub async fn withhold(visitor: &Visitor, image: &Image, is_withheld: bool, allowed: Condition) -> laravel::Result<()> {
    db::transaction(async |_| {
        let (checker, mut image) = held(image, visitor, allowed).await?;
        if image.withheld_at.is_some() == is_withheld {
            return Ok(());
        }
        let withheld_at: Option<Timestamp> = is_withheld.then(|| laravel::now().into());
        update!(image {
            withheld_at: withheld_at
        })
        .await?;

        let photo = image.name.clone();
        let (action, deed) = if is_withheld {
            (Action::Withhold, Deed::PhotoWithheld { photo })
        } else {
            (Action::ShowAgain, Deed::PhotoShownAgain { photo })
        };
        record(visitor, checker, &image, action, deed).await
    })
    .await
}

/// Deletes a photo for good. The row goes at once, and with it all access. The files follow.
pub async fn delete(visitor: &Visitor, image: &Image, files: &LargeFiles) -> laravel::Result<()> {
    let (id, version_id) = (image.id, image.version_id);
    // Before anything is locked, because the storage may be slow. If it does not answer, the photo goes all the same,
    // and only counts for the owner's space. A copy that is replaced right now differs by next to nothing.
    let (original, copies) = stored_bytes(image, files).await.unwrap_or_else(|error| {
        laravel::report(error);
        (0, 0)
    });
    db::transaction(async |_| {
        let (owner, image) = held(image, visitor, Dataset::managed_by(visitor)).await?;
        create!(ImageDeletion {
            image_id: id,
            version_id: version_id,
            deleted_at: laravel::now(),
        })
        .await?;
        let (photo, has_original) = (image.name.clone(), image.original_key.is_some());
        record(
            visitor,
            owner,
            &image,
            Action::DeletePhoto,
            Deed::PhotoDeleted { photo },
        )
        .await?;
        reports::close_for_deleted(&image, owner.id).await?;
        presentations::forget_photo(id).await?;
        image.delete().await?;
        // An original that has ended in the meantime was taken off then.
        let bytes = copies + if has_original { original } else { 0 };
        originals::count_less(version_id, bytes).await?;
        Ok(())
    })
    .await?;

    // The photo is gone already, so trouble here is not the owner's. The hourly command does it then.
    let job = DeletePhotoFiles {
        version_id,
        image_id: id,
    };
    if let Err(error) = job.dispatch().await {
        laravel::report(error);
    }

    Ok(())
}

/// What a photo adds to `derived_bytes`: its original, and the copies that are shown.
async fn stored_bytes(image: &Image, files: &LargeFiles) -> laravel::Result<(i64, i64)> {
    let size = async |key: String| -> laravel::Result<i64> { Ok(i64::try_from(files.size(&key).await?.unwrap_or(0))?) };
    let original = size(Image::original_key_of(image.version_id, image.id)).await?;
    let mut copies = 0;
    if let Some(run_id) = image.current_run_id {
        for copy in ImageSize::ALL {
            copies += size(Image::copy_key(image.version_id, image.id, run_id, copy)).await?;
        }
    }

    Ok((original, copies))
}

/// The photo as it is now, which stays so until the transaction ends, and who is asking.
async fn held<'a>(image: &Image, visitor: &'a Visitor, allowed: Condition) -> laravel::Result<(&'a User, Image)> {
    let gone = || laravel::abort(404);
    let checker = visitor.account().ok_or_else(gone)?;
    Dataset::locked_or_404(image.dataset_id, allowed).await?;
    lock_status(image.version_id).await?.ok_or_else(gone)?;

    Ok((checker, Image::find(image.id).await?.ok_or_else(gone)?))
}

/// With names, because the record must outlast the photo and the account.
pub async fn record(
    visitor: &Visitor,
    person: &User,
    image: &Image,
    action: Action,
    deed: Deed,
) -> laravel::Result<()> {
    let details = Details {
        by: person.name_and_address(),
        deed,
    };
    create!(AccessLog {
        user_id: person.id,
        dataset_id: image.dataset_id,
        version_id: image.version_id,
        image_id: image.id,
        action: action,
        through: visitor.through().way(),
        token_id: visitor.token_id(),
        details: details,
    })
    .await?;

    Ok(())
}
