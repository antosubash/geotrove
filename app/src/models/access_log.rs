use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Download,
}

/// The way in, without the token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Browser,
    Script,
    Assistant,
}

/// Who used a dataset, and when. Rows are only ever added.
#[model]
pub struct AccessLog {
    pub id: u64,
    /// Empty for a guest.
    pub user_id: Option<u64>,
    pub dataset_id: Uuid,
    pub version_id: Uuid,
    /// Empty when it was the original.
    pub attachment_id: Option<Uuid>,
    pub action: Action,
    /// Where the download started: above 0 when it continues an earlier one or asks for a piece.
    pub bytes_from: i64,
    pub through: Way,
    /// The token of a script or an assistant. It may have ended since.
    pub token_id: Option<i64>,
    pub created_at: Timestamp,
}
