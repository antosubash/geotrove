use laravel::container::Inject;
use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::deletions;
use crate::services::large_files::LargeFiles;

/// Removes the files of a deleted photo from the storage. `deletions:clean` does what this could not.
#[derive(Queueable)]
pub struct DeletePhotoFiles {
    pub version_id: Uuid,
    pub image_id: Uuid,
}

#[job(name = "images.delete_files", timeout = 10.minutes())]
impl DeletePhotoFiles {
    pub async fn handle(self, files: Inject<LargeFiles>) -> laravel::Result<()> {
        // Only what the list names, and never what a job says alone.
        deletions::remove_files_of_photo(&files, self.version_id, self.image_id).await
    }
}
