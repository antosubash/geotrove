use laravel::db::{self, FromRow, col};
use laravel::inertia::{self, Page, props};
use laravel::time::Timestamp;
use serde_json::json;

use super::PER_PAGE;
use crate::models::Status;
use crate::services::reasons;
use crate::services::sizes::readable_size;

#[derive(FromRow)]
struct Failure {
    owner: String,
    email: String,
    size_bytes: i64,
    failure_reason: Option<String>,
    imported: bool,
    failed_at: Timestamp,
}

/// The reasons of the converter come from a fixed list of sentences and name nothing from the file. Those of a failed
/// import can name a file, so they stay with the owner.
pub async fn index() -> laravel::Result<Page> {
    let failures = db::table("dataset_versions as v")
        .join("datasets as d", col("d.id").eq(col("v.dataset_id")))
        .join("users as u", col("u.id").eq(col("d.owner_id")))
        .filter(col("v.status").eq(Status::Failed))
        // A failed version never changes again.
        .select([
            "u.name as owner",
            "u.email",
            "v.size_bytes",
            "v.failure_reason",
            "v.updated_at as failed_at",
        ])
        // The row stays when an import fails, and goes when its files have arrived.
        .left_join("zenodo_imports as i", col("i.version_id").eq(col("v.id")))
        .add_select([db::raw!("i.version_id is not null").alias("imported")])
        .order_by(col("v.updated_at").desc())
        .order_by("v.id")
        .paginate::<Failure>(PER_PAGE)
        .await?
        .map(|failure| {
            json!({
                "owner": failure.owner,
                "email": failure.email,
                "size": readable_size(failure.size_bytes.unsigned_abs()),
                "reason": failure
                    .failure_reason
                    .filter(|_| !failure.imported)
                    .map(|reason| reasons::in_readers_language(&reason)),
                "imported": failure.imported,
                "failed_at": failure.failed_at,
            })
        });

    Ok(inertia::render("admin/conversions", props! { failures }))
}
