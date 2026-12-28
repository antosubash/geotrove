use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Remembers which single photo was deleted, so that its files go too and a restored backup does not bring it back.
/// Photos that went with their dataset are not here, but in `DatasetDeletion` with their version.
#[model]
pub struct ImageDeletion {
    pub id: u64,
    pub image_id: Uuid,
    pub version_id: Uuid,
    pub deleted_at: Timestamp,
    /// When the storage was last seen to hold nothing of the photo.
    pub files_deleted_at: Option<Timestamp>,
}
