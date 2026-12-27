use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{DatasetVersion, Grant, Invitation, User};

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
    /// The token that created it, if a program did.
    pub created_through: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub versions: HasMany<DatasetVersion>,
    #[has_many]
    pub grants: HasMany<Grant>,
    #[has_many]
    pub invitations: HasMany<Invitation>,
}
