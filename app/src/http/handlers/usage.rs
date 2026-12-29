//! How often a dataset was opened and downloaded, for its owner, and the totals of all for administrators.

use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::models::{Dataset, DatasetKind, User};
use crate::services::usage;

pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;

    Ok(inertia::render(
        "datasets/usage",
        props! {
            "dataset" => json!({
                "id": dataset.id,
                "title": dataset.title,
                "is_collection": dataset.kind == DatasetKind::Images,
            }),
            "months" => usage::months(Some(dataset.id)).await?,
        },
    ))
}

pub async fn all() -> laravel::Result<Page> {
    Ok(inertia::render(
        "admin/usage",
        props! { "months" => usage::months(None).await? },
    ))
}
