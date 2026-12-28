use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::notices;

/// Tells the owner by email that a file is ready, or that its import or conversion has failed.
#[derive(Queueable)]
pub struct TellAboutFile {
    pub version_id: Uuid,
}

// As often as Laravel tries an email that is queued itself.
#[job(name = "notices.file", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellAboutFile {
    pub async fn handle(self) -> laravel::Result<()> {
        notices::file(self.version_id).await
    }
}
