//! When a version is released, so that everyone who sees its dataset gets it. Only `release` checks access.

use laravel::db;
use laravel::model::update;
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

/// Whether the next file has to say what has changed. An archive only adds photos, so there is nothing to explain.
pub async fn needs_note(dataset: &Dataset) -> laravel::Result<bool> {
    Ok(dataset.kind == DatasetKind::Data && has_released(dataset.id).await?)
}

/// Whether anything of the dataset was ever released, also if it is withdrawn now.
async fn has_released(dataset_id: laravel::str::Uuid) -> laravel::Result<bool> {
    DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset_id) & DatasetVersion::released_at.is_not_null())
        .exists()
        .await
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
        if version.status != Status::Ready {
            return Err(laravel::abort_with(
                409,
                "Only a version that is ready can be released.",
            ));
        }
        if version.withdrawn_at.is_some() {
            return Err(laravel::abort_with(409, "A withdrawn version cannot be released."));
        }

        update!(version {
            released_at: laravel::now()
        })
        .await?;

        Ok(version)
    })
    .await
}
