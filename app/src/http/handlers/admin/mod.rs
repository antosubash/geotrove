//! The administration screens. `administrators_only` guards all of them.
//!
//! An administrator has no right to see private data, so nothing here gives the title, the file name
//! or the id of a dataset. The one exception is a reported photo, in `reports`.

pub mod accounts;
pub mod conversions;
pub mod datasets;
pub mod groups;
pub mod reports;
pub mod settings;
pub mod storage;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{DatasetVersion, Status, User};
use crate::services::sizes::readable_size;
use crate::services::{storage_use, warnings};

/// How many rows a list shows at once.
const PER_PAGE: u64 = 50;

pub async fn show() -> laravel::Result<Page> {
    let week_ago = laravel::now().minus(7.days());
    let failed = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(Status::Failed) & DatasetVersion::updated_at.ge(week_ago))
        .count()
        .await?;
    let disabled = User::query().filter(User::disabled_at.is_not_null()).count().await?;

    Ok(inertia::render(
        "admin/index",
        props! {
            "accounts" => json!({ "all": User::query().count().await?, "disabled": disabled }),
            "stored" => readable_size(storage_use::in_total().await?.total()),
            "failed_this_week" => failed,
            "warnings" => warnings::recent().await?,
            "checked_lately" => warnings::is_checked().await?,
        },
    ))
}
