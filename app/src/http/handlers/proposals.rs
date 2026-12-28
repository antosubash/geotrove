use laravel::auth::Auth;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::models::{Dataset, User};
use crate::policies::Visitor;
use crate::services::proposals::{self, Answer};

/// What AI assistants have proposed and the person has not decided yet.
pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    let waiting = proposals::waiting_for(&user).await?;
    let ids: Vec<_> = waiting.iter().map(|proposal| proposal.dataset_id).collect();
    let datasets = Dataset::query().filter(Dataset::id.is_in(ids)).get().await?;
    let waiting: Vec<_> = waiting
        .iter()
        .filter_map(|proposal| {
            // Not one that was deleted a moment ago.
            let dataset = datasets.iter().find(|dataset| dataset.id == proposal.dataset_id)?;
            Some(json!({
                "id": proposal.id,
                "kind": proposal.change["kind"],
                "title": dataset.title,
                "created_at": proposal.created_at,
            }))
        })
        .collect();

    Ok(inertia::render("proposals/index", props! { "proposals" => waiting }))
}

pub async fn show(user: Authenticated<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let (proposal, seen) = proposals::shown(&user, id).await?;

    Ok(inertia::render("proposals/show", props! { proposal, seen }))
}

pub async fn confirm(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    let visitor = Visitor::of(&auth).await?;
    let user = visitor.account().ok_or_else(|| laravel::abort(404))?;
    // Check access before the form, or a wrong form would answer something other than 404.
    proposals::shown(user, id).await?;
    let answer = request.validate::<Answer>().await?;
    let message = proposals::confirm(&visitor, id, answer).await?;

    Ok(redirect!(index).with("status", message))
}

pub async fn destroy(user: Authenticated<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    proposals::decline(&user, id).await?;

    Ok(redirect!(index).with("status", lang::get!("Declined. Nothing has changed.")))
}
