use std::time::Instant;

use laravel::container::Inject;
use laravel::prelude::*;
use laravel::queue::{Attempt, Queueable, job};
use laravel::str::Uuid;

use crate::models::{DatasetVersion, Kind, Status};
use crate::services::covering::{self, Covered};
use crate::services::deletions;
use crate::services::large_files::LargeFiles;
use crate::services::lost_jobs;
use crate::services::scratch::Scratch;

/// The name of the job in the queue.
pub const NAME: &str = "photos.cover";

/// Covers the faces and number plates in some photos of an archive, and comes back for the next ones.
#[derive(Queueable)]
pub struct CoverPhotos {
    pub version_id: Uuid,
}

#[job(
    name = "photos.cover",
    // Has a worker of its own, so that no upload waits for a collection that takes hours, and does one at a time,
    // because the models need much memory.
    queue = "photos",
    unique_for = 8.days(),
    timeout = 24.hours(),
    retry_for = 7.days(),
    max_errors = 3,
    backoff = 1.minutes(),
)]
impl CoverPhotos {
    fn unique_id(&self) -> Uuid {
        self.version_id
    }

    /// Whatever stops this, the photos that are not covered yet stay `waiting`. The hourly clean-up sends a new job for
    /// them when this one has given up.
    pub async fn handle(
        self,
        job: &Attempt,
        files: Inject<LargeFiles>,
        scratch: Inject<Scratch>,
    ) -> laravel::Result<()> {
        let version = DatasetVersion::find(self.version_id).await?;
        let is_ready = |version: &DatasetVersion| version.kind == Kind::Images && version.status == Status::Ready;
        let Some(version) = version.filter(is_ready) else {
            return Ok(());
        };
        // A worker that was killed leaves its attempt behind.
        if !scratch.end_all(version.id).await? {
            job.release(1.minutes());
            return Ok(());
        }

        let start = Instant::now();
        let covered = covering::cover_next(version.id, &files, &scratch).await;
        if deletions::is_deleted(version.id).await? {
            // This worker may have stored copies after all files of the version were removed.
            return deletions::remove_files(&files, version.id).await;
        }
        match covered? {
            Covered::All | Covered::NotWanted => {}
            Covered::Some => {
                // The queue takes the oldest job that is due, so without this the other collections would wait for all
                // of this one. Each of them gets about as long as this turn took. With a shorter
                // delay, the first ones could be due again before the last ones had a turn.
                let others = lost_jobs::queued(NAME).await?.len().saturating_sub(1);
                let turn = start.elapsed().as_secs().max(1);
                job.release(i64::try_from(turn * others as u64)?.seconds());
            }
            Covered::Later(delay) => job.release(delay.minutes()),
        }

        Ok(())
    }
}
