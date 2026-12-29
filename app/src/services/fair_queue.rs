//! Sends uploads to be converted and records to be imported. These can take hours, so only so many of each person are in
//! the queue at a time. The others wait outside it, or a person with many files would keep everyone else waiting.

use laravel::prelude::*;
use laravel::queue::{Next, middleware};
use laravel::str::Uuid;
use laravel::{cache, db};

use crate::jobs::{ConvertVersion, ImportZenodo, convert_version, import_zenodo};
use crate::models::{Dataset, DatasetVersion, Status};
use crate::services::lost_jobs;

/// One fewer than the workers in `docker-compose.yml`, so that nobody takes them all.
const EACH_AT_ONCE: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Convert,
    Import,
}

impl Work {
    /// The status of the versions that still need it.
    fn status(self) -> Status {
        match self {
            Self::Convert => Status::Converting,
            Self::Import => Status::Importing,
        }
    }

    fn job(self) -> &'static str {
        match self {
            Self::Convert => convert_version::NAME,
            Self::Import => import_zenodo::NAME,
        }
    }

    /// Whether there was no job for this version yet.
    async fn send(self, version_id: Uuid) -> laravel::Result<bool> {
        let sent = match self {
            Self::Convert => ConvertVersion { version_id }.dispatch().await?,
            Self::Import => ImportZenodo { version_id }.dispatch().await?,
        };

        Ok(sent.is_some())
    }
}

/// Sends the files of this person that have waited longest, as many as may be in the queue. Call it whenever one of them
/// starts to wait or no longer needs its place; twice does no harm. Returns how many it sent.
pub async fn send_next(work: Work, owner_id: u64) -> laravel::Result<usize> {
    // One after the other for each person, or two at the same time could send more than there are places. Not in a
    // transaction: the queue gets its jobs only once that has ended.
    cache::lock(&format!("fair-queue:{}:{owner_id}", work.job()), 1.minutes())?
        .block(20.seconds())
        .get(async || send_next_in_turn(work, owner_id).await)
        .await
}

async fn send_next_in_turn(work: Work, owner_id: u64) -> laravel::Result<usize> {
    let datasets = Dataset::query()
        .filter(Dataset::owner_id.eq(owner_id))
        .pluck(Dataset::id)
        .await?;
    // The last change of these is when they got this status.
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.is_in(datasets) & DatasetVersion::status.eq(work.status()))
        .order_by(DatasetVersion::updated_at.asc())
        .order_by(DatasetVersion::id.asc())
        .pluck(DatasetVersion::id)
        .await?;
    let queued = lost_jobs::queued(work.job()).await?;
    let waiting: Vec<Uuid> = versions.iter().copied().filter(|id| !queued.contains(id)).collect();
    let free = EACH_AT_ONCE.saturating_sub(versions.len() - waiting.len());

    let mut sent = 0;
    for id in waiting.into_iter().take(free) {
        // It may have had a job that got lost.
        lost_jobs::forget(work.job(), id).await?;
        sent += usize::from(work.send(id).await?);
    }

    Ok(sent)
}

/// `send_next` for the owner of a version that starts to wait, once the open transaction has ended. What that saved stays,
/// so trouble here is not that of whoever did it: the hourly clean-up tries again.
pub async fn send_after_commit(work: Work, version_id: Uuid) -> laravel::Result<()> {
    db::after_commit(async move || {
        send_for(work, version_id).await.unwrap_or_else(laravel::report);

        Ok(())
    })
    .await
}

async fn send_for(work: Work, version_id: Uuid) -> laravel::Result<()> {
    if let Some(version) = DatasetVersion::find(version_id).await?
        && let Some(owner_id) = owner_of(&version).await?
    {
        send_next(work, owner_id).await?;
    }

    Ok(())
}

async fn owner_of(version: &DatasetVersion) -> laravel::Result<Option<u64>> {
    Ok(Dataset::find(version.dataset_id).await?.map(|dataset| dataset.owner_id))
}

/// Sends what waits for these people once the open transaction has ended, because a dataset of theirs was deleted or has
/// a new owner. Trouble is not that of whoever did it: the hourly clean-up tries again.
pub async fn send_for_after_commit(owners: impl IntoIterator<Item = u64>) -> laravel::Result<()> {
    let owners: Vec<u64> = owners.into_iter().collect();

    db::after_commit(async move || {
        for owner_id in owners {
            for work in [Work::Convert, Work::Import] {
                if let Err(error) = send_next(work, owner_id).await {
                    laravel::report(error);
                }
            }
        }

        Ok(())
    })
    .await
}

/// Sends new jobs for work that got lost, for example because the queue was emptied. Returns how many.
pub async fn send_lost(work: Work) -> laravel::Result<usize> {
    let mut owners = Vec::new();
    // Among them are those that still wait for their turn.
    for version in lost_jobs::versions(work.status(), work.job()).await? {
        owners.extend(owner_of(&version).await?);
    }
    owners.sort_unstable();
    owners.dedup();

    let mut sent = 0;
    for owner_id in owners {
        sent += send_next(work, owner_id).await?;
    }

    Ok(sent)
}

/// Sends the next file of the same person when the job has ended. One that failed for good calls
/// `when_ended` itself, because its version is only marked as failed after this.
#[middleware]
pub async fn then_the_next(next: Next, work: Work, version_id: Uuid) -> laravel::Result<()> {
    let result = next.run().await;
    when_ended(work, version_id).await;

    result
}

/// Trouble here is not that of the job. The hourly clean-up tries again.
pub async fn when_ended(work: Work, version_id: Uuid) {
    send_after(work, version_id).await.unwrap_or_else(laravel::report);
}

async fn send_after(work: Work, version_id: Uuid) -> laravel::Result<()> {
    // Without a version, its dataset was deleted, which sends the next one itself.
    let Some(version) = DatasetVersion::find(version_id).await? else {
        return Ok(());
    };
    // Otherwise the job comes back later and keeps its place.
    if version.status != work.status()
        && let Some(owner_id) = owner_of(&version).await?
    {
        send_next(work, owner_id).await?;
    }

    Ok(())
}
