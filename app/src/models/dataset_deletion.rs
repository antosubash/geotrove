use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Remembers what was deleted, so that its files go too and a restored backup does not bring it back.
#[model]
pub struct DatasetDeletion {
    pub id: u64,
    pub dataset_id: Uuid,
    /// Empty in the one row that stands for the dataset itself.
    pub version_id: Option<Uuid>,
    pub deleted_at: Timestamp,
    /// When the storage was last seen to hold nothing of the version.
    pub files_deleted_at: Option<Timestamp>,
}
