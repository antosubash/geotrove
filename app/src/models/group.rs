use laravel::model::{BelongsTo, HasMany, model};
use laravel::time::Timestamp;

use crate::models::User;

/// People who get access together. Whoever joins later gets what the group has, and whoever leaves loses it.
#[model]
pub struct Group {
    pub id: u64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub members: HasMany<GroupMember>,
}

#[model]
pub struct GroupMember {
    pub id: u64,
    pub group_id: u64,
    pub user_id: u64,
    /// The name and address of the administrator who added them, as they were then.
    pub added_by: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub group: BelongsTo<Group>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}
