use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::notices;

/// Tells someone by email that a dataset is shared with them.
#[derive(Queueable)]
pub struct TellAboutShare {
    pub dataset_id: Uuid,
    pub user_id: u64,
}

// As often as Laravel tries an email that is queued itself.
#[job(name = "notices.share", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellAboutShare {
    pub async fn handle(self) -> laravel::Result<()> {
        notices::share(self.dataset_id, self.user_id).await
    }
}
