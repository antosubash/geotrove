use laravel::db::Condition;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Lets one administrator see one dataset until `expires_at`. The access log holds the same reason, for its owner.
#[model]
pub struct AdminOpening {
    pub id: u64,
    pub user_id: u64,
    pub dataset_id: Uuid,
    pub reason: String,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
}

impl AdminOpening {
    /// The hour is not over.
    pub fn active() -> Condition {
        AdminOpening::expires_at.gt(laravel::now())
    }
}
