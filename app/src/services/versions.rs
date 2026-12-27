//! When a version is released, so that everyone who sees its dataset gets it. Nothing here checks access.

use laravel::model::update;
use laravel::time::Timestamp;

use crate::models::{Dataset, DatasetVersion, Kind, Status};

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

    // A later file could replace a good one by mistake. An archive only adds photos.
    let waits = (version.kind != Kind::Images && has_released(id).await?)
        || (version.needs_release
            && Dataset::query()
                .filter(Dataset::id.eq(id) & Dataset::open_to_others())
                .exists()
                .await?);

    Ok((!waits).then(|| laravel::now().into()))
}

/// Whether anything of the dataset was ever released, also if it is withdrawn now.
pub async fn has_released(dataset_id: laravel::str::Uuid) -> laravel::Result<bool> {
    DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset_id) & DatasetVersion::released_at.is_not_null())
        .exists()
        .await
}

/// Shows a version to everyone who sees its dataset. Doing it twice keeps the first date.
pub async fn release(version: &DatasetVersion) -> laravel::Result<DatasetVersion> {
    // Checked and changed in one step: it may be withdrawn or released at the same moment.
    let waiting = DatasetVersion::id.eq(version.id)
        & DatasetVersion::status.eq(Status::Ready)
        & DatasetVersion::withdrawn_at.is_null()
        & DatasetVersion::released_at.is_null();
    update!(DatasetVersion::query().filter(waiting) {
        released_at: laravel::now()
    })
    .await?;

    let version = DatasetVersion::find(version.id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    if version.released_at.is_some() {
        return Ok(version);
    }

    Err(laravel::abort_with(
        409,
        if version.status == Status::Ready {
            "A withdrawn version cannot be released."
        } else {
            "Only a version that is ready can be released."
        },
    ))
}
