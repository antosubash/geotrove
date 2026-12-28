//! Deletes the originals of photos some time after somebody has checked them. They show every face, and hold what the
//! camera wrote into them, so they are not kept longer than needed unless the owner wants that.

use laravel::cache;
use laravel::db::{self, Condition};
use laravel::feature;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::http::handlers::datasets;
use crate::jobs::TellAboutOriginals;
use crate::mail::OriginalsEndEmail;
use crate::models::{Dataset, Image, ImageState, User};
use crate::policies::Visitor;
use crate::services::images::lock_status;
use crate::services::institute_brand;
use crate::services::language;
use crate::services::large_files::LargeFiles;
use crate::settings;

/// How many days after the check an original goes, if its owner was told in time.
pub const KEPT_DAYS: i64 = 30;

/// How many days before that the owner gets an email. It names a day one earlier, so that they have a week.
const NOTICE_DAYS: i64 = 8;

/// Says whether the originals of a collection stay. Those that are gone do not come back.
pub async fn keep(visitor: &Visitor, dataset_id: Uuid, is_kept: bool) -> laravel::Result<()> {
    db::transaction(async |_| {
        // Waits for `end`, which holds the dataset too, so that no original goes after the owner said to keep it.
        let mut dataset = Dataset::locked_or_404(dataset_id, Dataset::managed_by(visitor)).await?;
        if dataset.keep_originals == is_kept {
            return Ok(());
        }
        update!(dataset {
            keep_originals: is_kept,
            // Whoever stops keeping them is told by email first, like everyone else.
            originals_announced_at: None,
            originals_announced_to: None,
        })
        .await
    })
    .await
}

/// Ends the originals whose time has come: from now on nobody gets them, and `remove_ended` deletes the files.
pub async fn end_old(files: &LargeFiles) -> laravel::Result<usize> {
    let photos: Vec<Image> = Image::query().filter(is_due()).get().await?;

    let mut ended = 0;
    for photo in photos {
        // Trouble with one must not keep the others. The next run tries it again.
        match end(&photo, files).await {
            Ok(true) => ended += 1,
            Ok(false) => {}
            Err(error) => laravel::report(error),
        }
    }

    Ok(ended)
}

/// Photos with an original that is still there, checked before this moment. The check of an older copy does not count, and
/// neither does one without a date.
fn is_checked(before: Timestamp) -> Condition {
    let is_checked_before: Condition = db::raw!(
        "EXISTS (SELECT 1 FROM image_runs WHERE image_runs.id = images.current_run_id AND image_runs.checked_at < {before})"
    )
    .into();

    Image::state.eq(ImageState::Checked) & Image::original_key.is_not_null() & is_checked_before
}

/// Checked long enough ago, and the owner does not keep the originals and was told about this one in time.
fn is_due() -> Condition {
    let before: Timestamp = laravel::now().minus(KEPT_DAYS.days()).into();

    is_checked(before) & is_announced(laravel::now().minus(NOTICE_DAYS.days()).into())
}

/// The present owner was told before this moment that the original of this photo goes, and can still answer.
fn is_announced(before: Timestamp) -> Condition {
    db::raw!(
        "EXISTS (
            SELECT 1 FROM datasets JOIN image_runs ON image_runs.id = images.current_run_id
                                   JOIN users ON users.id = datasets.owner_id
            WHERE datasets.id = images.dataset_id AND NOT datasets.keep_originals AND users.disabled_at IS NULL
              AND datasets.originals_announced_to = datasets.owner_id
              AND datasets.originals_announced_at <= {before}
              AND image_runs.checked_at < datasets.originals_announced_at)"
    )
    .into()
}

/// Has owners told by email a week before originals go. One email is about all photos that are checked by then, so there is
/// at most one in about three weeks for a collection. Without a mail server nobody is told, and so nothing goes.
pub async fn announce() -> laravel::Result<()> {
    if feature::value(settings::mail_server).await?.is_none() {
        return Ok(());
    }
    let ids: Vec<Uuid> = Dataset::query().filter(is_untold()).pluck(Dataset::id).await?;
    for dataset_id in ids {
        // Once a day at most: an address that takes no email must not be tried every hour.
        if cache::add(&format!("originals-announced:{dataset_id}"), true, 23.hours()).await? {
            TellAboutOriginals { dataset_id }.dispatch().await?;
        }
    }

    Ok(())
}

/// Collections with originals that would go soon, and whose owner can still be told about them.
fn is_untold() -> Condition {
    let soon: Timestamp = laravel::now().minus((KEPT_DAYS - NOTICE_DAYS).days()).into();
    let untold = is_checked(soon) & !is_announced(laravel::now().into());

    Dataset::keep_originals.eq(false)
        & Dataset::owner.exists_where(User::disabled_at.is_null())
        & Dataset::images.exists_where(untold)
}

/// Sends the email to the owner. Being told is no matter of taste, so it also goes to people who turned off the others.
pub async fn tell(dataset_id: Uuid) -> laravel::Result<()> {
    // The server could be gone since the job was sent. The email would then only be in a log.
    if feature::value(settings::mail_server).await?.is_none() {
        return Ok(());
    }
    let dataset = Dataset::query()
        .with(Dataset::owner)
        .filter(Dataset::id.eq(dataset_id) & is_untold())
        .first()
        .await?;
    let Some(dataset) = dataset else {
        return Ok(());
    };
    let now: Timestamp = laravel::now().into();
    let photos = Image::query()
        .filter(Image::dataset_id.eq(dataset_id) & is_checked(now))
        .count()
        .await?;
    // A day early, because the owner may be in another time zone.
    let from = now.plus((NOTICE_DAYS - 1).days());
    let reader = language::of_reader(Some(&dataset.owner)).await?;
    institute_brand::show_in_emails().await?;
    laravel::mail::to(&*dataset.owner)
        .locale(reader)
        .send(OriginalsEndEmail {
            app: laravel::config().app.name.clone(),
            title: dataset.title.clone(),
            photos,
            kept_days: KEPT_DAYS,
            from: language::in_language_of(reader, || language::written_day(from)),
            url: format!("{}#originals", route!(datasets::show, dataset_id)?),
        })
        .await?;

    // Only now, so that nothing goes if the email could not be sent.
    let owner_id = i64::try_from(dataset.owner_id)?;
    db::query!(
        "UPDATE datasets SET originals_announced_at = {now}, originals_announced_to = {owner_id}
         WHERE id = {dataset_id} AND NOT keep_originals"
    )
    .update()
    .await?;

    Ok(())
}

/// Someone who gets their account back could not answer what they were told before, so they are told again.
pub async fn forget_announcements_to(user: &User) -> laravel::Result<()> {
    update!(Dataset::query().filter(Dataset::owner_id.eq(user.id) & Dataset::originals_announced_at.is_not_null()) {
        originals_announced_at: None::<Timestamp>,
        originals_announced_to: None::<i64>,
    })
    .await?;

    Ok(())
}

/// How many originals go soon, and from when on, as the owner was told.
#[derive(Serialize)]
pub struct Ending {
    photos: u64,
    from: Timestamp,
}

pub async fn ending(dataset: &Dataset) -> laravel::Result<Option<Ending>> {
    let Some(announced_at) = dataset.originals_announced_at else {
        return Ok(None);
    };
    let photos = Image::dataset_id.eq(dataset.id) & is_checked(announced_at) & is_announced(laravel::now().into());
    let first: Option<Timestamp> = db::table("images")
        .filter(photos.clone())
        .join("image_runs", db::raw!("image_runs.id = images.current_run_id"))
        .min("image_runs.checked_at")
        .await?;
    let Some(first) = first else {
        return Ok(None);
    };

    Ok(Some(Ending {
        photos: Image::query().filter(photos).count().await?,
        // Those of one email may go weeks apart, so this is the day of the next one.
        from: announced_at.plus(NOTICE_DAYS.days()).max(first.plus(KEPT_DAYS.days())),
    }))
}

/// The version stores less from the same moment on, so that a stopped run, a backup or the deletion of the photo never
/// counts the file twice or not at all.
async fn end(photo: &Image, files: &LargeFiles) -> laravel::Result<bool> {
    let (id, version_id) = (photo.id, photo.version_id);
    let key = Image::original_key_of(version_id, id);
    let bytes = i64::try_from(files.size(&key).await?.unwrap_or(0))?;

    db::transaction(async |_| {
        // Whoever checks or covers a photo again holds the dataset as well, so it stays as it is meanwhile.
        let dataset = Dataset::query()
            .filter(Dataset::id.eq(photo.dataset_id))
            .lock_for_update()
            .first()
            .await?;
        if dataset.is_none() {
            return Ok(false);
        }
        lock_status(version_id).await?;
        let due = Image::query().filter(Image::id.eq(id) & is_due());
        let Some(mut photo) = due.first().await? else {
            return Ok(false);
        };
        update!(photo {
            original_key: None,
            original_ended_at: laravel::now()
        })
        .await?;
        count_less(version_id, bytes).await?;
        Ok(true)
    })
    .await
}

/// Removes the files of originals that ended a day ago. Not at once, because a backup that has begun still needs those
/// that its dump of the database names.
pub async fn remove_ended() -> laravel::Result<()> {
    let before = laravel::now().minus(1.days());
    let photos = Image::query().filter(Image::original_ended_at.lt(before)).get().await?;
    for photo in photos {
        let key = Image::original_key_of(photo.version_id, photo.id);
        // The file first, so that a run that is stopped in between is repeated.
        if let Err(error) = storage::disk("s3")?.delete(&key).await {
            laravel::report(error);
            continue;
        }
        // Its owner may have deleted the photo by now, which is no fault.
        let id = photo.id;
        db::query!("UPDATE images SET original_ended_at = NULL WHERE id = {id}")
            .update()
            .await?;
    }

    Ok(())
}

/// Takes files of photos that are gone off what their version stores. Without a number, the archive counts as a whole,
/// and must go on doing so.
pub async fn count_less(version_id: Uuid, bytes: i64) -> laravel::Result<()> {
    db::query!(
        "UPDATE dataset_versions SET derived_bytes = greatest(derived_bytes - {bytes}, 0)
         WHERE id = {version_id} AND derived_bytes IS NOT NULL"
    )
    .update()
    .await?;

    Ok(())
}
