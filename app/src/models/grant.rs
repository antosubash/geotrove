use laravel::db::Condition;
use laravel::model::{BelongsTo, model, row};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::{Value, json};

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

impl Grant {
    /// Everyone a dataset is shared with. Only for people who may share it.
    pub async fn listed(dataset_id: Uuid) -> laravel::Result<Vec<Value>> {
        let grants = Grant::query()
            .with(Grant::user)
            .filter(Grant::dataset_id.eq(dataset_id))
            .order_by(Grant::id.asc())
            .get()
            .await?;

        Ok(grants
            .iter()
            .map(|grant| {
                json!({
                    "id": grant.id,
                    "name": grant.user.name,
                    "email": grant.user.email,
                    "expires_at": grant.expires_at,
                })
            })
            .collect())
    }

    /// The end date has not passed.
    pub fn active() -> Condition {
        Grant::expires_at.is_null() | Grant::expires_at.gt(laravel::now())
    }

    /// Gives access, or changes when it ends. One statement, so that doing it twice at once does not fail.
    pub async fn give(dataset_id: Uuid, user_id: u64, expires_at: Option<Timestamp>) -> laravel::Result<()> {
        Grant::upsert(
            [row!(Grant {
                dataset_id: dataset_id,
                user_id: user_id,
                expires_at: expires_at,
            })],
            (Grant::dataset_id, Grant::user_id),
            [Grant::expires_at],
        )
        .await?;

        Ok(())
    }
}
