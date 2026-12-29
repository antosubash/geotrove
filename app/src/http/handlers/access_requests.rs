//! Asking for access to a dataset, and the page with the requests that someone answers or has sent.

use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::lang;
use laravel::pagination;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

use crate::models::{AccessDecision, AccessRequest, Dataset, User};
use crate::policies::Visitor;
use crate::services::access_requests::{self, Guest, New};
use crate::services::language;
use crate::validation::Storable;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
enum View {
    /// Those that wait for this person's answer.
    Waiting,
    /// Those for their datasets that were answered, also by an owner before them.
    Answered,
    /// Those that this person has sent.
    Sent,
}

/// Something else in the address counts as left out.
#[laravel::query]
struct Wanted {
    view: Option<View>,
}

pub async fn index(auth: Auth<User>, request: Request) -> laravel::Result<Response> {
    let visitor = Visitor::of(&auth).await?;
    let view = match request.query::<Wanted>().await?.view {
        Some(view) => view,
        // Whoever has only asked starts with what became of that.
        None if access_requests::has_only_sent(&visitor).await? => View::Sent,
        None => View::Waiting,
    };
    let requests = match view {
        View::Waiting => access_requests::waiting_for(&visitor).await?,
        View::Answered => access_requests::answered_by(&visitor).await?,
        View::Sent => access_requests::sent_by(&visitor).await?,
    };

    // Whoever has just answered the last one on a page would read that none waits.
    let last = requests.last_page();
    if pagination::current_page() > last {
        // Or the page would not say why an answer failed.
        request.session()?.reflash();
        return Ok(Redirect::to(requests.with_query_string().url(last)).into_response());
    }

    Ok(inertia::render("access-requests/index", props! { view, requests }).into_response())
}

#[laravel::input]
#[validate(anyone)]
pub struct Question {
    #[validate(required, max_length(1000), Storable)]
    reason: String,
    /// The terms as the page showed them.
    #[validate(Storable)]
    terms: Option<String>,
    #[serde(default)]
    accepted: bool,
}

/// What someone without an account gives besides.
#[laravel::input]
#[validate(anyone)]
pub struct Address {
    #[validate(required, max_length(255), Storable)]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), Storable)]
    email: String,
}

pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    let visitor = Visitor::of(&auth).await?;
    // Check access before the form, or a wrong form would answer something other than 404.
    Dataset::found_or_404(&visitor, id).await?;
    let form = request.validate::<Question>().await?;
    let guest = match visitor.account() {
        Some(_) => None,
        None => Some(request.validate::<Address>().await?),
    };
    let guest = match &guest {
        Some(Address { name, email }) => Some(Guest {
            name,
            email,
            language: language::of_request(&request).await?,
            network: request.ip_network(),
        }),
        None => None,
    };
    let status = guest.as_ref().map(|_| {
        // The same for every address, or the answer would tell who has an account or has asked before.
        lang::get!(
            "The owner decides about your request, and you get an email with the answer. If none comes within 90 days, the request has ended. A second request from this address is not passed on while one waits, or for 30 days after a refusal."
        )
    });
    access_requests::ask(
        &visitor,
        id,
        New {
            reason: &form.reason,
            terms: form.terms.as_deref(),
            accepted: form.accepted,
            guest,
        },
    )
    .await?;

    let back = Redirect::back();
    Ok(match status {
        Some(status) => back.with("status", status),
        None => back,
    })
}

#[laravel::input]
#[validate(anyone)]
pub struct Answer {
    #[validate(required)]
    decision: Option<AccessDecision>,
    /// The moment access ends. A form that asks for a date must send the end of that day where the owner is.
    expires_at: Option<Timestamp>,
    #[validate(max_length(1000), Storable)]
    answer: Option<String>,
}

pub async fn decide(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let asked = AccessRequest::decidable_or_404(&auth, id).await?;
    let form = request.validate::<Answer>().await?;
    let decision = form.decision.ok_or_else(|| laravel::abort(422))?;
    let expires_at = form.expires_at.filter(|_| decision == AccessDecision::Granted);
    if expires_at.is_some_and(|end| end <= laravel::now().into()) {
        invalid!(expires_at => lang::get!("Choose a date in the future."));
    }
    let visitor = Visitor::of(&auth).await?;
    access_requests::decide(&visitor, &asked, decision, expires_at, form.answer.as_deref()).await?;

    Ok(Redirect::back())
}

pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let request = AccessRequest::sent_or_404(&auth, id).await?;
    access_requests::take_back(&request).await?;

    Ok(Redirect::back())
}
