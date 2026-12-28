use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::notices;

/// Tells someone who checks a collection by email that a report hides one of its photos.
#[derive(Queueable)]
pub struct TellAboutReport {
    pub report_id: Uuid,
    pub user_id: u64,
}

// As often as Laravel tries an email that is queued itself.
#[job(name = "notices.report", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellAboutReport {
    pub async fn handle(self) -> laravel::Result<()> {
        notices::report(self.report_id, self.user_id).await
    }
}
