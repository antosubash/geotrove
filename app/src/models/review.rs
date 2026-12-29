use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Dataset, DatasetVersion, Group};

/// The owner of a dataset asks for someone to look at it before everyone gets it. `policies/review.rs` says which ones
/// wait and for whom.
#[model]
pub struct Review {
    pub id: Uuid,
    pub dataset_id: Uuid,
    /// The group that the owner was told, also if another one reviews since. Empty once it is deleted.
    pub group_id: Option<u64>,
    /// The version that is to be released, if this is about one. Reviewers see it before others.
    pub version_id: Option<Uuid>,
    /// The owner at that time.
    pub asked_by: Option<u64>,
    /// A `services::reviews::Wanted`, which is done once someone approves.
    pub wish: Value,
    /// The state of the dataset when it was sent, or when it was approved.
    pub seen: Value,
    pub note: Option<String>,
    /// Empty while it waits. One that its owner takes back is deleted.
    pub approved: Option<bool>,
    pub answer: Option<String>,
    pub decided_by: Option<u64>,
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub dataset: BelongsTo<Dataset>,
    #[belongs_to]
    pub version: BelongsTo<Option<DatasetVersion>>,
    #[belongs_to]
    pub group: BelongsTo<Option<Group>>,
}
