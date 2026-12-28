use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Dataset, Image};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// A face, a number plate or anything else that is private.
    Private,
    Offensive,
    /// Copyright, or a wrong credit.
    Rights,
    /// A wrong place or date, or any other mistake.
    Mistake,
}

impl Reason {
    /// Whether others should not see the photo until someone has decided.
    pub fn is_urgent(self) -> bool {
        matches!(self, Self::Private | Self::Offensive)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Keep,
    Withhold,
    Corrected,
    Deleted,
}

/// What someone said about a photo that they could see, and what became of it.
#[model]
pub struct ImageReport {
    pub id: Uuid,
    pub dataset_id: Uuid,
    /// Empty once the photo is deleted.
    pub image_id: Option<Uuid>,
    /// Who reported it. Those who decide are not told.
    pub user_id: Option<u64>,
    /// Of someone without an account who wants to know what becomes of it, until it is decided. Nobody is shown it.
    pub email: Option<String>,
    /// Of the email about that.
    pub language: Option<String>,
    pub reason: Reason,
    /// Whether the photo is hidden from others until someone has decided.
    pub hides: bool,
    pub note: Option<String>,
    pub decision: Option<Verdict>,
    /// The copy that was looked at, if the decision was to keep it.
    pub kept_run_id: Option<Uuid>,
    pub decided_by: Option<u64>,
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub dataset: BelongsTo<Dataset>,
    #[belongs_to]
    pub image: BelongsTo<Option<Image>>,
    #[has_many(foreign_key = "report_id")]
    pub notices: HasMany<ReportNotice>,
}

/// Someone who decides was told about a report by email.
#[model]
pub struct ReportNotice {
    pub id: u64,
    pub report_id: Uuid,
    pub user_id: u64,
    pub created_at: Timestamp,
}
