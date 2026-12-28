//! What the owner of a dataset sees of who opened and downloaded it.

use laravel::auth::Auth;
use laravel::db::{self, FromRow, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{Action, Dataset, DatasetKind, Details, User, Way};

const PER_PAGE: u64 = 50;

/// One line of the log.
#[derive(FromRow, Serialize)]
struct Line {
    action: Action,
    /// Empty for guests, and for an account that is gone.
    name: Option<String>,
    guest: bool,
    version: Option<i32>,
    through: Way,
    details: Option<Details>,
    /// Set when it was a file that came with the original, not the original itself.
    attached: bool,
    /// Empty for an original, and once the attached file is gone.
    attachment: Option<String>,
    /// Set when it was a photo of a collection.
    pictured: bool,
    /// The file name of the photo. Empty for anything else, and once the photo is gone.
    photo: Option<String>,
    /// The latest of what the line stands for.
    at: Timestamp,
    /// How often, for a line that stands for several: the downloads of one day, or what guests did.
    times: i64,
}

pub async fn index(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;

    // A day is a day in UTC. The pieces of one download share a line, and so does all that guests
    // did; each visit of a person and each change by an administrator has its own. Only pieces that start a download are counted,
    // but a day with nothing else still says 1.
    let entries = db::table("access_logs as l")
        .left_join("users as u", col("u.id").eq(col("l.user_id")))
        .left_join("dataset_versions as v", col("v.id").eq(col("l.version_id")))
        .left_join("attachments as a", col("a.id").eq(col("l.attachment_id")))
        .left_join("images as i", col("i.id").eq(col("l.image_id")))
        .select((
            col("l.action"),
            col("u.name"),
            db::raw!("l.user_id is null").alias("guest"),
            col("v.number").alias("version"),
            col("l.through"),
            col("l.details"),
            db::raw!("l.attachment_id is not null").alias("attached"),
            col("a.name").alias("attachment"),
            db::raw!("l.image_id is not null").alias("pictured"),
            col("i.name").alias("photo"),
            db::raw!("max(l.created_at)").alias("at"),
            db::raw!("greatest(1, count(*) filter (where coalesce(l.bytes_from, 0) = 0))").alias("times"),
        ))
        .filter(col("l.dataset_id").eq(dataset.id))
        .group_by([
            db::raw!("l.user_id"),
            db::raw!("u.name"),
            db::raw!("l.action"),
            db::raw!("v.number"),
            db::raw!("l.through"),
            db::raw!("l.details"),
            db::raw!("l.attachment_id"),
            db::raw!("a.name"),
            db::raw!("l.image_id"),
            db::raw!("i.name"),
            db::raw!("case when l.user_id is null or l.action = 'download' then l.created_at::date end"),
            db::raw!("case when l.user_id is not null and l.action <> 'download' then l.id end"),
        ])
        .order_by(db::raw!("max(l.created_at)").desc())
        .order_by(db::raw!("max(l.id)").desc())
        .simple_paginate::<Line>(PER_PAGE)
        .await?;

    Ok(inertia::render(
        "datasets/log",
        props! {
            "dataset" => serde_json::json!({
                "id": dataset.id,
                "title": dataset.title,
                "is_collection": dataset.kind == DatasetKind::Images,
            }),
            entries,
        },
    ))
}
