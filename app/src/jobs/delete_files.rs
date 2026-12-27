use laravel::container::Inject;
use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::services::deletions;
use crate::services::large_files::LargeFiles;

/// Removes the files of a deleted dataset from the storage. `deletions:clean` does what this could not.
#[derive(Queueable)]
pub struct DeleteFiles {
    pub dataset_id: Uuid,
}

#[job(name = "datasets.delete_files", timeout = 10.minutes())]
impl DeleteFiles {
    pub async fn handle(self, files: Inject<LargeFiles>) -> laravel::Result<()> {
        deletions::remove_files_of(&files, self.dataset_id).await
    }
}
