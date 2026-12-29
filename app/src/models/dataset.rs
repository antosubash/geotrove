use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{
    AccessRequest, AdminOpening, DatasetVersion, Grant, Image, ImageReport, Invitation, Project, Review, User,
};

/// What the owner of a dataset has agreed to. Each level opens more than the one before, and `None` opens nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AgreedAccess {
    /// The owner and members of its project may see it. Without a project, that is nobody.
    Shared,
    /// Staff may see it too.
    Internal,
    /// Everyone may see it.
    Public,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DatasetKind {
    /// Rasters and vector files.
    Data,
    /// A collection of photos. It never changes into the other kind.
    Images,
}

/// Load one with `visible_or_404`, `editable_or_404`, `managed_or_404` or, for an upload, `fillable_or_404` from
/// `policies/dataset.rs`, never as a handler argument.
#[model]
pub struct Dataset {
    pub id: Uuid,
    pub owner_id: u64,
    #[default]
    pub kind: DatasetKind,
    /// When the owner confirmed that they may upload the photos of this collection.
    pub rights_confirmed_at: Option<Timestamp>,
    /// Whether the originals of checked photos stay. Otherwise `services/originals.rs` deletes them.
    #[default]
    pub keep_originals: bool,
    /// When an email last told the owner that originals are about to go. It says so about photos checked before that.
    pub originals_announced_at: Option<Timestamp>,
    /// The owner whom it told. Someone who gets the collection later is told anew.
    pub originals_announced_to: Option<i64>,
    pub title: String,
    pub description: String,
    pub licence: String,
    /// One per line, like `authors`.
    #[default]
    pub keywords: String,
    #[default]
    pub authors: String,
    pub covers_from: Option<Date>,
    pub covers_to: Option<Date>,
    pub source_url: Option<String>,
    pub source_doi: Option<String>,
    /// Whether AI assistants may read it for the people who can.
    #[default]
    pub open_to_assistants: bool,
    /// Can only narrow who sees the dataset, never open it further than `agreed_access` and `public_from`.
    pub project_id: Option<Uuid>,
    /// Empty while it is held back. Empty it whenever the dataset leaves its project.
    pub agreed_access: Option<AgreedAccess>,
    /// From this moment on it counts as if its owner had agreed to make it public. Empty it whenever the dataset is closed
    /// further or leaves its project, or an old date would open it later.
    pub public_from: Option<Timestamp>,
    /// Whether its owner lets everyone read its details and ask for access, unless its project is closed to them. It says
    /// nothing any more once the dataset is public: see `is_on_request`. Clear it whenever the dataset leaves its project or
    /// its owner.
    #[default]
    pub on_request: bool,
    /// What people have to accept who ask for access from now on. Those whom the owner adds accept nothing.
    pub terms: Option<String>,
    /// When someone last approved what its owner lets everyone see or find. Empty if nobody has: it was agreed, or a version
    /// released, while nobody reviewed.
    pub reviewed_at: Option<Timestamp>,
    /// The token that created it, if a program did.
    pub created_through: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub owner: BelongsTo<User>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[has_many]
    pub versions: HasMany<DatasetVersion>,
    #[has_many]
    pub grants: HasMany<Grant>,
    #[has_many]
    pub invitations: HasMany<Invitation>,
    #[has_many]
    pub openings: HasMany<AdminOpening>,
    #[has_many]
    pub images: HasMany<Image>,
    #[has_many]
    pub reports: HasMany<ImageReport>,
    #[has_many]
    pub access_requests: HasMany<AccessRequest>,
    #[has_many]
    pub reviews: HasMany<Review>,
}

impl Dataset {
    /// What the owner has agreed to as of now, and the moment it becomes public, if that still lies ahead.
    pub fn agreed_now(&self) -> (Option<AgreedAccess>, Option<Timestamp>) {
        match self.public_from {
            Some(moment) if moment <= laravel::now().into() => (Some(AgreedAccess::Public), None),
            moment => (self.agreed_access, moment),
        }
    }

    /// Whether its owner agreed that everyone may see or find it, now or on a day, whatever its project allows.
    pub fn is_meant_for_everyone(&self) -> bool {
        self.agreed_access == Some(AgreedAccess::Public) || self.public_from.is_some() || self.on_request
    }

    /// Whether its owner lets everyone find it who may not open it.
    pub fn is_on_request(&self) -> bool {
        self.on_request && self.agreed_now().0 != Some(AgreedAccess::Public)
    }
}
