use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::models::Verdict;
use crate::services::language::Language;
use crate::services::notices;

/// Tells someone without an account by email what became of their report. It holds all that the email needs, because the
/// address is no longer with the report.
#[derive(Queueable)]
pub struct TellReporter {
    pub email: String,
    pub language: Language,
    pub dataset_id: Uuid,
    pub verdict: Verdict,
}

// As often as Laravel tries an email that is queued itself.
#[job(name = "notices.reporter", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellReporter {
    pub async fn handle(self) -> laravel::Result<()> {
        notices::outcome(self).await
    }
}
