//! How much of the storage people use, and how much they may.
//!
//! The administration screens leave out unfinished uploads and imports, because nobody knows yet how much of them has
//! arrived. For the limit they count in full, or several at once would pass it together.

use std::collections::HashMap;
use std::num::NonZeroU64;

use laravel::db::{self, Builder, Expr, FromRow, IntoExpr, col};
use laravel::pagination::Paginator;
use laravel::validation::InvalidInput;
use laravel::{feature, lang};
use serde_json::{Value, json};

use crate::models::{Status, User};
use crate::services::sizes::readable_size;
use crate::settings;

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

/// What one person may store, and what is taken already.
#[derive(Clone, Copy, Debug)]
pub struct Allowance {
    used: u64,
    /// Nothing if there is no limit.
    limit: Option<u64>,
}

impl Allowance {
    pub async fn of(user: &User) -> laravel::Result<Self> {
        // The files of a failed import are being removed. One question for everything: with two, a file that arrives
        // in between could be missing from both answers.
        let failed_import = col("import.version_id").is_not_null() & col("dataset_versions.status").eq(Status::Failed);
        let used = versions()
            .join("datasets", col("datasets.id").eq(col("dataset_versions.dataset_id")))
            .filter(col("datasets.owner_id").eq(user.id) & !failed_import)
            .first::<StorageUse>()
            .await?
            .unwrap_or_default();

        Ok(Self {
            used: used.total(),
            limit: limit_of(user, usual_limit().await?),
        })
    }

    fn left(self) -> Option<u64> {
        self.limit.map(|limit| limit.saturating_sub(self.used))
    }

    /// Why this many more bytes cannot be stored, or nothing if they can.
    pub fn no_room_for(self, bytes: u64) -> Option<String> {
        let (limit, left) = (self.limit?, self.left()?);
        let missing = bytes.checked_sub(left).filter(|missing| *missing > 0)?;

        Some(lang::get!(
            "This is :missing more than you have room for. Of your :limit of storage, :left is left. Unfinished uploads and imports count too. Give up an upload on the page of its dataset.",
            missing = readable_size(missing),
            limit = readable_size(limit),
            left = readable_size(left),
        ))
    }

    /// For the pages of the person themselves.
    pub fn shown(self) -> Value {
        json!({
            "used": readable_size(self.used),
            "limit": self.limit.map(readable_size),
            "left": self.left().map(readable_size),
        })
    }
}

/// The limit for everyone who has none of their own.
pub async fn usual_limit() -> laravel::Result<Option<u64>> {
    Ok(feature::value(settings::storage_limit).await?.map(NonZeroU64::get))
}

pub fn limit_of(user: &User, usual: Option<u64>) -> Option<u64> {
    user.storage_limit.map(i64::unsigned_abs).or(usual)
}

/// Refuses files that the owner has no room for, with a message for this field of the form. Only the owner is told how
/// much there is: `by` is whoever adds the files, who may be an editor.
///
/// Call it in the transaction that adds the version. Until that ends, no other file of the same person is let in.
/// Lock the dataset before, not after: an invitation takes both in that order, and each could wait for the other.
pub async fn make_room(owner_id: u64, by: Option<&User>, bytes: u64, field: &str) -> laravel::Result<()> {
    let owner = User::query()
        .filter(User::id.eq(owner_id))
        .lock_for_update()
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    if let Some(reason) = Allowance::of(&owner).await?.no_room_for(bytes) {
        let is_owner = by.is_some_and(|user| user.id == owner_id);
        let mut errors = InvalidInput::new();
        errors.add(
            field,
            if is_owner {
                reason
            } else {
                lang::get!("The owner of this dataset has no room for this file. Ask them to make some.")
            },
        );
        return Err(errors.into());
    }

    Ok(())
}

/// Everyone who stores something, with the largest first.
pub async fn largest_first(per_page: u64) -> laravel::Result<Paginator<OwnerUse>> {
    let original = original_bytes();
    by_owner()
        .order_by(db::raw!("sum({original} + coalesce(attached.bytes, 0) + coalesce(derived_bytes, 0))").desc())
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
    versions().filter(col("import.version_id").is_null() & col("dataset_versions.status").ne(Status::Uploading))
}

/// The size of an original, or nothing once it is deleted: the archive of a collection goes when its photos are stored.
/// Photos that were stored before anyone measured them count as much as their archive. A version that was made again
/// from the file of an earlier one adds nothing, because the file is kept once.
fn original_bytes() -> Expr {
    let ready = Status::Ready;
    let unmeasured = db::raw!("status = {ready} and derived_bytes is null").into_expr();
    // An upload or import keeps its file as `originals/{its version}/source.…`.
    let of_another = db::raw!(
        "original_key like 'originals/%/%' and original_key not like 'originals/' || dataset_versions.id || '/%'"
    )
    .into_expr();
    db::raw!(
        "case when ({of_another}) then 0 when original_deleted_at is null or ({unmeasured}) then size_bytes else 0 end"
    )
    .into_expr()
}

/// Every version, with what it adds up to.
fn versions() -> Builder {
    let ready = Status::Ready;
    let original = original_bytes();
    // As with originals, a file that an earlier version has too is kept once.
    let own = db::raw!("sum(size_bytes) filter (where key like 'attachments/' || version_id || '/%')");
    let attached = db::table("attachments")
        .select(("version_id", own.alias("bytes")))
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
        .select((
            db::raw!("coalesce(sum({original} + coalesce(attached.bytes, 0)), 0)::bigint").alias("originals"),
            db::raw!("coalesce(sum(derived_bytes), 0)::bigint").alias("derived"),
            db::raw!("count(*) filter (where status = {ready} and derived_bytes is null)").alias("unmeasured"),
        ))
}
