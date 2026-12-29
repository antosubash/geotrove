use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Dataset, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AccessDecision {
    Granted,
    Refused,
}

/// Someone asks the owner of a dataset for access. `policies/access_request.rs` says which ones wait.
#[model]
pub struct AccessRequest {
    pub id: Uuid,
    /// Empty once the dataset is deleted.
    pub dataset_id: Option<Uuid>,
    /// Who asks. The request goes when they close their account.
    pub user_id: Option<u64>,
    /// Of someone without an account, like `email` and `language`. Nobody has confirmed it, and it goes some time after
    /// the decision.
    pub name: Option<String>,
    pub email: Option<String>,
    pub language: Option<String>,
    pub reason: String,
    /// What they accepted, word for word: the owner may change the terms later.
    pub terms: Option<String>,
    pub terms_accepted_at: Option<Timestamp>,
    pub decision: Option<AccessDecision>,
    /// What the owner wrote with the decision.
    pub answer: Option<String>,
    pub decided_at: Option<Timestamp>,
    /// When it ended without a decision, because nobody could ask for the dataset any more.
    pub ended_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub dataset: BelongsTo<Option<Dataset>>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}
