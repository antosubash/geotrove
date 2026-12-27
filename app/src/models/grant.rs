use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Dataset, User};

/// Lets one person see one dataset, until `expires_at` if that is set.
#[model]
pub struct Grant {
    pub id: u64,
    pub dataset_id: Uuid,
    pub user_id: u64,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub dataset: BelongsTo<Dataset>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}
