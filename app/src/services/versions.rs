//! When a version is released, so that everyone who sees its dataset gets it. `listed` and `release` check access.

use laravel::db::{self, Builder};
use laravel::lang;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::models::{Dataset, DatasetKind, DatasetVersion, Kind, Status};
use crate::policies::Visitor;
use crate::services::reviews::{self, Wanted};

/// The moment to store for a version that becomes ready now, or `None` if someone has to look at it first.
///
/// Call it in the transaction that makes the version ready, before that locks the version. It holds the dataset, so
/// that two files that become ready at once are not both taken for the first.
pub async fn release_date(version: &DatasetVersion) -> laravel::Result<Option<Timestamp>> {
    let id = version.dataset_id;
    let dataset = Dataset::query().filter(Dataset::id.eq(id)).lock_for_update().first();
    let Some(dataset) = dataset.await? else {
        // Deleted, and the version with it.
        return Ok(None);
    };

    // An archive only adds photos, and others see each one only once someone has checked it. A later file could replace a good one by mistake.
    let waits = version.kind != Kind::Images
        && (has_released(id).await? || (version.needs_release && dataset.is_open_to_others().await?));

    Ok((!waits).then(|| laravel::now().into()))
}

/// The versions with a page of their own that this visitor may see, newest first. Archives of photos have none.
pub fn listed(dataset_id: Uuid, visitor: &Visitor) -> Builder<DatasetVersion> {
    with_a_page(dataset_id).filter(DatasetVersion::visible_to(visitor))
}

/// The versions that people learn of who can find the dataset but not open it.
pub fn released(dataset_id: Uuid) -> Builder<DatasetVersion> {
    with_a_page(dataset_id).filter(DatasetVersion::shown())
}

fn with_a_page(dataset_id: Uuid) -> Builder<DatasetVersion> {
    DatasetVersion::query()
        .filter(
            DatasetVersion::dataset_id.eq(dataset_id)
                & DatasetVersion::status.eq(Status::Ready)
                & DatasetVersion::kind.ne(Kind::Images),
        )
        .order_by(DatasetVersion::number.desc())
}

/// Whether the next file has to say what has changed. An archive only adds photos, so there is nothing to explain.
pub async fn needs_note(dataset: &Dataset) -> laravel::Result<bool> {
    Ok(dataset.kind == DatasetKind::Data && has_released(dataset.id).await?)
}

/// Whether anything of the dataset was ever released, also if it is withdrawn now.
async fn has_released(dataset_id: Uuid) -> laravel::Result<bool> {
    DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset_id) & DatasetVersion::released_at.is_not_null())
        .exists()
        .await
}

/// Why a version that was never released cannot be now.
pub fn unreleasable(version: &DatasetVersion) -> Option<String> {
    if version.status != Status::Ready {
        Some(lang::get!("Only a version that is ready can be released."))
    } else if version.withdrawn_at.is_some() {
        Some(lang::get!("A withdrawn version cannot be released."))
    } else {
        None
    }
}

/// Shows a version to everyone who sees its dataset. Doing it twice keeps the first date.
///
/// The right to edit counts at this moment: an assistant loses it when someone else gets access.
pub async fn release(visitor: &Visitor, version: &DatasetVersion) -> laravel::Result<DatasetVersion> {
    release_as(visitor, version.dataset_id, version.id, Review::Missing).await
}

/// What `release` does for a version that everyone gets, once someone has approved it.
pub async fn release_reviewed(owner: &Visitor, dataset_id: Uuid, version_id: Uuid) -> laravel::Result<()> {
    release_as(owner, dataset_id, version_id, Review::Approved).await?;

    Ok(())
}

/// Asks the reviewers to release a version, or releases it at once if nobody has to look at it.
pub async fn send_for_release(visitor: &Visitor, version: &DatasetVersion, note: Option<&str>) -> laravel::Result<()> {
    release_as(visitor, version.dataset_id, version.id, Review::Asked(note)).await?;

    Ok(())
}

/// Whether someone else has looked at what everyone gets.
enum Review<'a> {
    Missing,
    /// The owner sends it, with a note.
    Asked(Option<&'a str>),
    Approved,
}

async fn release_as(
    visitor: &Visitor,
    dataset_id: Uuid,
    version_id: Uuid,
    review: Review<'_>,
) -> laravel::Result<DatasetVersion> {
    db::transaction(async |_| {
        let mut dataset = Dataset::locked_or_404(dataset_id, Dataset::edited_by(visitor)).await?;
        let mut version = DatasetVersion::query()
            .filter(DatasetVersion::id.eq(version_id) & DatasetVersion::dataset_id.eq(dataset_id))
            .lock_for_update()
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;

        if version.released_at.is_some() {
            return Ok(version);
        }
        if let Some(reason) = unreleasable(&version) {
            return Err(laravel::abort_with(409, reason));
        }
        if let Review::Approved = review {
            update!(dataset {
                reviewed_at: laravel::now()
            })
            .await?;
        } else if let Some(reason) = reviews::needed_to_release(&dataset).await? {
            let Review::Asked(note) = review else {
                invalid!(review => reason);
            };
            // It lets the reviewers in, and only the owner decides who sees the dataset.
            let owner = visitor.account().filter(|person| person.id == dataset.owner_id);
            let Some(owner) = owner else {
                invalid!(review => lang::get!("Only the owner of the dataset can send it for a review, on its page."));
            };
            reviews::send(owner, &dataset, &Wanted::Release { version_id }, note).await?;
            return Ok(version);
        } else if dataset.reviewed_at.is_some() {
            // Should someone review again one day, they have not seen this one.
            update!(dataset {
                reviewed_at: None::<Timestamp>
            })
            .await?;
        }

        update!(version {
            released_at: laravel::now()
        })
        .await?;
        // It may have been sent while someone had to look at it.
        reviews::end_for_version(version_id).await?;

        Ok(version)
    })
    .await
}
