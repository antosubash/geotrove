use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::notices;

/// Tells someone by email what the owner of a dataset has answered.
#[derive(Queueable)]
pub struct TellAboutAnswer {
    pub request_id: Uuid,
}

// As often as Laravel tries an email that is queued itself.
#[job(name = "notices.access_answer", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellAboutAnswer {
    pub async fn handle(self) -> laravel::Result<()> {
        notices::access_answer(self.request_id).await
    }
}
