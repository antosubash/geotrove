use laravel::db::Condition;
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{AgreedAccess, Dataset, Group, User};

/// The most that a project lets others see of its datasets. Each dataset's owner has to agree too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectAccess {
    /// For its owner alone, who sees none of the others' datasets through it either.
    Private,
    /// For its owner and members.
    Shared,
    /// For staff too.
    Internal,
    Public,
}

impl ProjectAccess {
    /// What has an effect of all that the owner of a dataset can agree to.
    pub fn at_most(self) -> Option<AgreedAccess> {
        match self {
            Self::Private => None,
            Self::Shared => Some(AgreedAccess::Shared),
            Self::Internal => Some(AgreedAccess::Internal),
            Self::Public => Some(AgreedAccess::Public),
        }
    }
}

/// Groups datasets.
#[model]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub owner_id: u64,
    pub access: ProjectAccess,
    /// What it is about, in Markdown.
    pub about: Option<String>,
    /// Shown first on its page, while it is published in this project.
    pub leading_presentation_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub members: HasMany<ProjectMember>,
    #[has_many]
    pub datasets: HasMany<Dataset>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Viewer,
    /// May also put their own datasets into the project.
    Contributor,
}

/// One person or one group in a project, until `expires_at` if that is set.
#[model]
pub struct ProjectMember {
    pub id: u64,
    pub project_id: Uuid,
    /// Either this or `group_id` is set, never both.
    pub user_id: Option<u64>,
    pub group_id: Option<u64>,
    pub role: Role,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
    #[belongs_to]
    pub group: BelongsTo<Option<Group>>,
}

impl ProjectMember {
    /// The end date has not passed.
    pub fn active() -> Condition {
        ProjectMember::expires_at.is_null() | ProjectMember::expires_at.gt(laravel::now())
    }
}
