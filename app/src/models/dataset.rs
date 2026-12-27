use laravel::model::{BelongsTo, HasMany, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{DatasetVersion, Grant, User};

/// Load one with `visible_or_404` or `managed_or_404` from `policies/dataset.rs`, never as a handler argument.
#[model]
pub struct Dataset {
    pub id: Uuid,
    pub owner_id: u64,
    pub title: String,
    pub description: String,
    pub licence: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub versions: HasMany<DatasetVersion>,
    #[has_many]
    pub grants: HasMany<Grant>,
}
