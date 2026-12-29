use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::notices;

/// Tells the owner of a dataset by email that someone asks for access.
#[derive(Queueable)]
pub struct TellAboutRequest {
    pub request_id: Uuid,
}

// As often as Laravel tries an email that is queued itself.
#[job(name = "notices.access_request", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellAboutRequest {
    pub async fn handle(self) -> laravel::Result<()> {
        notices::access_request(self.request_id).await
    }
}
