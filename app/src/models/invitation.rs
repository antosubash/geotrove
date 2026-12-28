use laravel::db::Condition;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::GrantRole;

/// Asks the reader of one mailbox to join, and gives them access to a dataset if it names one.
#[model]
pub struct Invitation {
    pub id: Uuid,
    pub dataset_id: Option<Uuid>,
    /// In lower case, as in `users`.
    pub email: String,
    #[serde(skip)]
    pub token_hash: String,
    pub invited_by: Option<u64>,
    /// What they may do with the dataset.
    #[default]
    pub role: GrantRole,
    /// When the access to the dataset ends.
    pub access_until: Option<Timestamp>,
    /// When the link stops working.
    pub expires_at: Timestamp,
    pub accepted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Invitation {
    /// Nobody has used it yet. It may be too old to work.
    pub fn unanswered() -> Condition {
        Invitation::accepted_at.is_null()
    }

    /// Its link still works.
    pub fn open() -> Condition {
        Self::unanswered() & Invitation::expires_at.gt(laravel::now())
    }
}
