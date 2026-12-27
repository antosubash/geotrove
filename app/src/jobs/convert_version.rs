use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

/// Turns an uploaded original into its map-ready copy.
#[derive(Queueable)]
pub struct ConvertVersion {
    pub version_id: Uuid,
}

// The lock ends by itself, so a job that was lost can be sent again.
#[job(name = "versions.convert", unique_for = 8.days())]
impl ConvertVersion {
    fn unique_id(&self) -> Uuid {
        self.version_id
    }

    // Task 4 of the build plan fills this in. Until then a version stays `converting`.
    pub async fn handle(self) -> laravel::Result<()> {
        Ok(())
    }
}
