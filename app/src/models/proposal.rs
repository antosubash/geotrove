use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Dataset, User};

/// A change that an AI assistant wants to make and that waits for the owner of the dataset. `services/proposals.rs`
/// says what it can be.
#[model]
pub struct Proposal {
    pub id: Uuid,
    /// The owner, who decides.
    pub user_id: u64,
    pub dataset_id: Uuid,
    /// The token of the assistant. It may have ended since.
    pub token_id: i64,
    /// A `Change`. Never updated, so that the owner confirms what they have read.
    pub change: Value,
    pub expires_at: Timestamp,
    pub answered_at: Option<Timestamp>,
    pub confirmed: Option<bool>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub dataset: BelongsTo<Dataset>,
}
