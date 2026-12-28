use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Dataset, DatasetVersion, ImageReport};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ImageState {
    /// Its copies hold no hidden file data, but faces and number plates are not covered yet.
    Waiting,
    Cleaned,
    Checked,
    Failed,
}

/// The copies of a photo that are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ImageSize {
    Small,
    Medium,
    Full,
}

impl ImageSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Full];

    /// The size that an address names.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "full" => Some(Self::Full),
            _ => None,
        }
    }

    /// The converter gives its files the same names.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Small => "small.jpg",
            Self::Medium => "medium.jpg",
            Self::Full => "full.jpg",
        }
    }
}

/// A photo of a collection. The table also has `position`, a PostGIS point that only SQL reads and writes.
#[model]
pub struct Image {
    pub id: Uuid,
    pub dataset_id: Uuid,
    pub version_id: Uuid,
    /// As the owner named the file. Only the owner sees it.
    pub name: String,
    pub checksum: Option<String>,
    /// Empty once nobody can get the original any more.
    pub original_key: Option<String>,
    /// When that was, until its file is removed too.
    pub original_ended_at: Option<Timestamp>,
    /// The run whose copies are shown.
    pub current_run_id: Option<Uuid>,
    pub taken_at: Option<DateTime>,
    pub direction: Option<f64>,
    /// Nothing if it is not known.
    pub licence: Option<String>,
    pub credit: Option<String>,
    pub source_url: Option<String>,
    pub state: ImageState,
    /// How often covering it has ended in an error.
    pub cover_tries: i32,
    /// Not before this time is it tried again.
    pub cover_after: Option<Timestamp>,
    /// The places that a person has marked, until they are covered.
    pub cover_areas: Option<Value>,
    pub failure_reason: Option<String>,
    pub withheld_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub dataset: BelongsTo<Dataset>,
    #[belongs_to]
    pub version: BelongsTo<DatasetVersion>,
    #[has_many]
    pub reports: HasMany<ImageReport>,
}

impl Image {
    /// Everything that is stored of the images of a version, so that it can be removed at once.
    pub fn folder_of(version_id: Uuid) -> String {
        format!("images/{version_id}")
    }

    /// Everything that is stored of an image. Built from ids, never from anything a user typed.
    pub fn folder(version_id: Uuid, id: Uuid) -> String {
        format!("{}/{id}", Self::folder_of(version_id))
    }

    pub fn original_key_of(version_id: Uuid, id: Uuid) -> String {
        format!("{}/original.jpg", Self::folder(version_id, id))
    }

    pub fn copy_key(version_id: Uuid, id: Uuid, run_id: Uuid, size: ImageSize) -> String {
        format!("{}/{run_id}/{}", Self::folder(version_id, id), size.file_name())
    }
}
