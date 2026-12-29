use laravel::container::Inject;
use laravel::lang;
use laravel::queue::{Attempt, IntoMiddleware, Queueable, job};
use laravel::str::Uuid;

use crate::services::fair_queue::{self, Work, then_the_next};
use crate::services::large_files::LargeFiles;
use crate::services::zenodo::{Trouble, Zenodo};
use crate::services::{deletions, imports};

/// The name of the job in the queue.
pub const NAME: &str = "versions.import-zenodo";

/// Fetches the files of a new version from Zenodo.
#[derive(Queueable)]
pub struct ImportZenodo {
    pub version_id: Uuid,
}

// The waits give a busy Zenodo about five hours. Every attempt continues where the last one stopped.
#[job(
    name = "versions.import-zenodo",
    // Has a worker of its own, so that neither emails nor conversions wait for a slow download.
    queue = "imports",
    unique_for = 8.days(),
    timeout = 24.hours(),
    retry_for = 7.days(),
    max_errors = 6,
    backoff = [1.minutes(), 5.minutes(), 30.minutes(), 1.hours(), 3.hours()],
)]
impl ImportZenodo {
    fn unique_id(&self) -> Uuid {
        self.version_id
    }

    fn middleware(&self) -> impl IntoMiddleware {
        then_the_next(Work::Import, self.version_id)
    }

    pub async fn handle(self, job: &Attempt, zenodo: Inject<Zenodo>, files: Inject<LargeFiles>) -> laravel::Result<()> {
        in_english();
        let result = imports::run(&zenodo, &files, self.version_id).await;
        if deletions::is_deleted(self.version_id).await? {
            // This worker may have stored something after all files of the version were removed.
            return deletions::remove_files(&files, self.version_id).await;
        }

        match result {
            Err(error) if matches!(error.downcast_ref(), Some(Trouble::Refused(_))) => {
                job.fail(error);
                Ok(())
            }
            result => result,
        }
    }

    async fn failed(self, error: &laravel::Error, files: Inject<LargeFiles>) -> laravel::Result<()> {
        in_english();
        // Without a reason, the page says that the server is to blame.
        let reason = error.downcast_ref::<Trouble>().map(ToString::to_string);

        let result = imports::give_up(&files, self.version_id, reason).await;
        fair_queue::when_ended(Work::Import, self.version_id).await;

        result
    }
}

/// A job takes the language of the request that sent it. The reason of a failure is stored, and others read it, also
/// through the API.
fn in_english() {
    lang::set_locale("en");
}
