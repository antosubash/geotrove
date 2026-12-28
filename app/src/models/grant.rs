use laravel::Enum;
use laravel::db::Condition;
use laravel::model::{BelongsTo, model, row};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Dataset, Group, User};

/// What a grant lets someone do. Only the owner shares, withdraws and deletes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GrantRole {
    #[default]
    Viewer,
    /// May also change details and style, and upload and release versions.
    Editor,
}

impl GrantRole {
    /// As a word for messages.
    pub fn allows(self) -> &'static str {
        match self {
            Self::Viewer => "see",
            Self::Editor => "edit",
        }
    }
}

/// Lets one person or one group see one dataset, or edit it, until `expires_at` if that is set.
#[model]
pub struct Grant {
    pub id: u64,
    pub dataset_id: Uuid,
    /// Either this or `group_id` is set, never both.
    pub user_id: Option<u64>,
    pub group_id: Option<u64>,
    #[default]
    pub role: GrantRole,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub dataset: BelongsTo<Dataset>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
    #[belongs_to]
    pub group: BelongsTo<Option<Group>>,
}

impl Grant {
    /// The people and groups a dataset is shared with. A group has no address. Only for people who may share it.
    pub async fn listed(dataset_id: Uuid) -> laravel::Result<Vec<Value>> {
        let grants = Grant::query()
            .with((Grant::user, Grant::group))
            .filter(Grant::dataset_id.eq(dataset_id))
            .order_by(Grant::id.asc())
            .get()
            .await?;

        Ok(grants
            .iter()
            .map(|grant| {
                let (name, email) = named(grant.user.as_ref(), grant.group.as_ref());
                json!({
                    "id": grant.id,
                    "name": name,
                    "email": email,
                    "role": grant.role,
                    "expires_at": grant.expires_at,
                })
            })
            .collect())
    }

    /// The end date has not passed.
    pub fn active() -> Condition {
        Grant::expires_at.is_null() | Grant::expires_at.gt(laravel::now())
    }

    /// Gives access, or changes the role and when it ends. One statement, so that doing it twice at once does not fail.
    pub async fn give(
        dataset_id: Uuid,
        user_id: u64,
        role: GrantRole,
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<()> {
        Grant::upsert(
            [row!(Grant {
                dataset_id: dataset_id,
                user_id: user_id,
                role: role,
                expires_at: expires_at,
            })],
            (Grant::dataset_id, Grant::user_id),
            (Grant::role, Grant::expires_at),
        )
        .await?;

        Ok(())
    }

    /// `give` for everyone who is in the group, now or later.
    pub async fn give_group(
        dataset_id: Uuid,
        group_id: u64,
        role: GrantRole,
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<()> {
        Grant::upsert(
            [row!(Grant {
                dataset_id: dataset_id,
                group_id: group_id,
                role: role,
                expires_at: expires_at,
            })],
            (Grant::dataset_id, Grant::group_id),
            (Grant::role, Grant::expires_at),
        )
        .await?;

        Ok(())
    }
}

/// The name of a person or a group, and the address of a person.
pub fn named<'a>(user: Option<&'a User>, group: Option<&'a Group>) -> (Option<&'a str>, Option<&'a str>) {
    match (user, group) {
        (Some(user), _) => (Some(&user.name), Some(&user.email)),
        (None, group) => (group.map(|group| group.name.as_str()), None),
    }
}
