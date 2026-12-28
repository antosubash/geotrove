use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::originals;

/// Tells the owner of a collection by email that originals of its photos are about to be deleted.
#[derive(Queueable)]
pub struct TellAboutOriginals {
    pub dataset_id: Uuid,
}

// If all tries fail, the clean-up sends another one a day later.
#[job(name = "notices.originals", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl TellAboutOriginals {
    pub async fn handle(self) -> laravel::Result<()> {
        originals::tell(self.dataset_id).await
    }
}
