use laravel::auth::{Auth, MustVerifyEmail};
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

use super::PER_PAGE;
use crate::models::User;
use crate::services::sizes::readable_size;
use crate::services::{accounts, storage_use};

const GIGABYTE: f64 = 1_000_000_000.0;

#[laravel::query]
pub struct Search {
    #[default]
    search: String,
}

pub async fn index(auth: Auth<User>, Query(Search { search }): Query<Search>) -> laravel::Result<Page> {
    let own_id = auth.id().await?;
    // PostgreSQL cannot compare with a text that holds a zero byte.
    let search = search.replace('\0', "").trim().to_owned();

    let mut query = User::query().order_by(User::name.asc()).order_by(User::id.asc());
    if !search.is_empty() {
        query = query.filter(User::name.contains(&search) | User::email.contains(&search));
    }
    let users = query.paginate(PER_PAGE).await?.with_query_string();
    let used = storage_use::of_accounts(users.items().iter().map(|user| user.id).collect()).await?;
    let usual_limit = storage_use::usual_limit().await?;
    let now: Timestamp = laravel::now().into();
    let users = users.map(|user| {
        json!({
            "id": user.id,
            "name": user.name,
            "email": user.email,
            "is_confirmed": user.has_verified_email(),
            "is_admin": user.is_admin,
            "is_self": own_id == Some(user.id),
            "staff_until": user.staff_date().filter(|until| *until > now),
            "last_login_at": user.last_login_at,
            "disabled_at": user.disabled_at,
            "stored": readable_size(used.get(&user.id).copied().unwrap_or_default().total()),
            "limit": storage_use::limit_of(&user, usual_limit).map(readable_size),
            // In gigabytes, as it is typed.
            "own_limit": user.storage_limit.map(|bytes| bytes as f64 / GIGABYTE),
        })
    });

    Ok(inertia::render(
        "admin/accounts",
        props! { search, users, "usual_limit" => usual_limit.map(readable_size) },
    ))
}

/// The database counts up to what fits an i64, so the rest is not found either.
async fn account_or_404(id: i64) -> laravel::Result<User> {
    let id = u64::try_from(id).map_err(|_| laravel::abort(404))?;

    User::find(id).await?.ok_or_else(|| laravel::abort(404))
}

pub async fn disable(auth: Auth<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let user = account_or_404(id).await?;
    let own_id = auth.id().await?;
    if own_id == Some(user.id) {
        return Err(laravel::abort_with(409, "You cannot disable your own account."));
    }

    accounts::disable(&user).await?;
    tracing::info!(user.id = user.id, by = own_id, "account disabled");

    Ok(Redirect::back().with("status", format!("The account of {} is disabled.", user.name)))
}

pub async fn enable(auth: Auth<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let user = account_or_404(id).await?;
    accounts::enable(&user).await?;
    let own_id = auth.id().await?;
    tracing::info!(user.id = user.id, by = own_id, "account enabled");

    Ok(Redirect::back().with("status", format!("{} can sign in again.", user.name)))
}

#[laravel::input]
// `administrators_only` has already checked who asks.
#[validate(authenticated)]
pub struct StorageLimit {
    /// Empty for the usual limit.
    #[validate(min_value(0), max_value(1_000_000), label = "limit")]
    gigabytes: Option<f64>,
}

/// Files that are there already stay, also when they are more than the new limit.
pub async fn limit_storage(
    auth: Auth<User>,
    Params(id): Params<i64>,
    Valid(StorageLimit { gigabytes }): Valid<StorageLimit>,
) -> laravel::Result<Redirect> {
    let mut user = account_or_404(id).await?;
    let bytes = gigabytes.map(|gigabytes| (gigabytes * GIGABYTE).round() as i64);
    update!(user { storage_limit: bytes }).await?;
    let own_id = auth.id().await?;
    tracing::info!(user.id = user.id, by = own_id, bytes, "storage limit changed");

    Ok(Redirect::back().with("status", format!("The storage limit of {} is saved.", user.name)))
}
