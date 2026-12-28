use laravel::queue::{Queueable, job};

use crate::services::notices;

/// Tells someone who checks collections by email how many reports wait for them.
#[derive(Queueable)]
pub struct TellAboutWaitingReports {
    pub user_id: u64,
}

// As often as Laravel tries an email that is queued itself.
#[job(name = "notices.waiting_reports", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellAboutWaitingReports {
    pub async fn handle(self) -> laravel::Result<()> {
        notices::waiting_reports(self.user_id).await
    }
}
