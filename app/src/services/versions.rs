//! When a version is released, so that everyone who sees its dataset gets it. `listed` and `release` check access.

use laravel::db::{self, Builder};
use laravel::model::update;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Dataset, DatasetKind, DatasetVersion, Kind, Status};
use crate::policies::Visitor;

/// The moment to store for a version that becomes ready now, or `None` if someone has to look at it first.
///
/// Call it in the transaction that makes the version ready, before that locks the version. It holds the dataset, so
/// that two files that become ready at once are not both taken for the first.
pub async fn release_date(version: &DatasetVersion) -> laravel::Result<Option<Timestamp>> {
    let id = version.dataset_id;
    let dataset = Dataset::query().filter(Dataset::id.eq(id)).lock_for_update().first();
    if dataset.await?.is_none() {
        // Deleted, and the version with it.
        return Ok(None);
    }

    // An archive only adds photos, and only the owner sees those. A later file could replace a good one by mistake.
    let waits = version.kind != Kind::Images
        && (has_released(id).await?
            || (version.needs_release
                && Dataset::query()
                    .filter(Dataset::id.eq(id) & Dataset::open_to_others())
                    .exists()
                    .await?));

    Ok((!waits).then(|| laravel::now().into()))
}

/// The versions with a page of their own that this visitor may see, newest first. Archives of photos have none.
pub fn listed(dataset_id: Uuid, visitor: &Visitor) -> Builder<DatasetVersion> {
    DatasetVersion::query()
        .filter(
            DatasetVersion::dataset_id.eq(dataset_id)
                & DatasetVersion::status.eq(Status::Ready)
                & DatasetVersion::kind.ne(Kind::Images)
                & DatasetVersion::visible_to(visitor),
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
pub fn unreleasable(version: &DatasetVersion) -> Option<&'static str> {
    if version.status != Status::Ready {
        Some("Only a version that is ready can be released.")
    } else if version.withdrawn_at.is_some() {
        Some("A withdrawn version cannot be released.")
    } else {
        None
    }
}

/// Shows a version to everyone who sees its dataset. Doing it twice keeps the first date.
///
/// The right to edit counts at this moment: an assistant loses it when someone else gets access.
pub async fn release(visitor: &Visitor, version: &DatasetVersion) -> laravel::Result<DatasetVersion> {
    db::transaction(async |_| {
        Dataset::locked_or_404(version.dataset_id, Dataset::edited_by(visitor)).await?;
        let mut version = DatasetVersion::query()
            .filter(DatasetVersion::id.eq(version.id))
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

        update!(version {
            released_at: laravel::now()
        })
        .await?;

        Ok(version)
    })
    .await
}
