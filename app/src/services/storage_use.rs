//! How much of the storage people use. Unfinished uploads and imports do not count, because nobody knows yet
//! how much of them has arrived.

use std::collections::HashMap;

use laravel::db::{self, Builder, FromRow, col};
use laravel::pagination::Paginator;

use crate::models::Status;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct StorageUse {
    /// With the attachments that came with them.
    pub originals: i64,
    /// Map copies and whatever else was made from the originals. The photos of an archive count here, because the
    /// archive itself is deleted.
    pub derived: i64,
    /// Versions from before the size of map copies was written down. `derived` misses them.
    pub unmeasured: i64,
}

impl StorageUse {
    pub fn total(&self) -> u64 {
        self.originals.saturating_add(self.derived).unsigned_abs()
    }
}

#[derive(FromRow)]
pub struct OwnerUse {
    pub owner_id: u64,
    pub name: String,
    pub email: String,
    originals: i64,
    derived: i64,
    unmeasured: i64,
}

impl OwnerUse {
    pub fn used(&self) -> StorageUse {
        StorageUse {
            originals: self.originals,
            derived: self.derived,
            unmeasured: self.unmeasured,
        }
    }
}

/// The files of everyone together.
pub async fn in_total() -> laravel::Result<StorageUse> {
    Ok(files().first::<StorageUse>().await?.unwrap_or_default())
}

/// The files of these accounts. Those without files are missing from the answer.
pub async fn of_accounts(ids: Vec<u64>) -> laravel::Result<HashMap<u64, StorageUse>> {
    let owners = by_owner().filter(col("users.id").is_in(ids)).get::<OwnerUse>().await?;

    Ok(owners.iter().map(|owner| (owner.owner_id, owner.used())).collect())
}

/// Everyone who stores something, with the largest first.
pub async fn largest_first(per_page: u64) -> laravel::Result<Paginator<OwnerUse>> {
    by_owner()
        .order_by(
            db::raw!(
                "sum(case when original_deleted_at is null then size_bytes else 0 end
                     + coalesce(attached.bytes, 0) + coalesce(derived_bytes, 0))"
            )
            .desc(),
        )
        .order_by("users.id")
        .paginate(per_page)
        .await
}

fn by_owner() -> Builder {
    files()
        .join("datasets", col("datasets.id").eq(col("dataset_versions.dataset_id")))
        .join("users", col("users.id").eq(col("datasets.owner_id")))
        .add_select(["users.id as owner_id", "users.name", "users.email"])
        .group_by(["users.id"])
}

fn files() -> Builder {
    let ready = Status::Ready;
    let attached = db::table("attachments")
        .select(("version_id", db::raw!("sum(size_bytes)").alias("bytes")))
        .group_by(["version_id"]);

    db::table("dataset_versions")
        .left_join(
            db::sub(attached, "attached"),
            col("attached.version_id").eq(col("dataset_versions.id")),
        )
        // This row exists while an import runs, and after it failed, when its files are removed.
        .left_join(
            "zenodo_imports as import",
            col("import.version_id").eq(col("dataset_versions.id")),
        )
        .filter(col("import.version_id").is_null() & col("dataset_versions.status").ne(Status::Uploading))
        .select((
            db::raw!(
                "coalesce(sum(case when original_deleted_at is null then size_bytes else 0 end
                              + coalesce(attached.bytes, 0)), 0)::bigint"
            )
            .alias("originals"),
            db::raw!("coalesce(sum(derived_bytes), 0)::bigint").alias("derived"),
            db::raw!("count(*) filter (where status = {ready} and derived_bytes is null)").alias("unmeasured"),
        ))
}
