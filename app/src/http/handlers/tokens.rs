use laravel::auth::PersonalAccessToken;
use laravel::axum::http::header;
use laravel::http::Response;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;
use crate::services::tokens::{self, Holder, WRITE};
use crate::validation::Storable;

#[laravel::input]
#[validate(authenticated)]
pub struct NewToken {
    #[validate(required, max_length(255), Storable)]
    name: String,
    holder: Holder,
    may_write: bool,
    #[validate(min_value(1), max_value(365))]
    days: i64,
}

pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    let now = laravel::now().into();
    let tokens: Vec<_> = PersonalAccessToken::of(&*user)
        .await?
        .iter()
        .rev()
        .map(|token| {
            json!({
                "id": token.id,
                "name": token.name,
                "holder": Holder::of(token),
                "may_write": token.can(WRITE),
                "last_used_at": token.last_used_at,
                "expires_at": token.expires_at,
                "has_expired": token.expires_at.is_some_and(|end| end <= now),
            })
        })
        .collect();

    Ok(inertia::render("tokens", props! { tokens }))
}

/// Answers with the secret instead of flashing it, because the session would store it in readable form.
pub async fn store(user: Authenticated<User>, Valid(form): Valid<NewToken>) -> laravel::Result<Response> {
    let token = tokens::issue(&user, &form.name, form.holder, form.may_write, form.days).await?;

    Ok(Json(json!({ "token": token.plain_text() }))
        .into_response()
        .with_header(header::CACHE_CONTROL, "no-store"))
}

pub async fn destroy(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    PersonalAccessToken::find(&*user, id)
        .await?
        .ok_or_else(|| laravel::abort(404))?
        .revoke()
        .await?;

    Ok(Redirect::back().with("status", "The token has ended."))
}
