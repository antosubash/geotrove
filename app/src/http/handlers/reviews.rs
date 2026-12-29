use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::lang;
use laravel::pagination;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{Review, User};
use crate::policies::Visitor;
use crate::services::reviews::{self, Decision};

/// What waits for this person.
pub async fn index(auth: Auth<User>, request: Request) -> laravel::Result<Response> {
    let reviews = reviews::waiting_for(&Visitor::of(&auth).await?).await?;

    // Whoever has just decided about the last one on a page would read that none waits.
    let last = reviews.last_page();
    if pagination::current_page() > last {
        // Or the page would not say what became of the decision.
        request.session()?.reflash();
        return Ok(Redirect::to(reviews.with_query_string().url(last)).into_response());
    }

    Ok(inertia::render("reviews/index", props! { reviews }).into_response())
}

pub async fn decide(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let review = Review::decidable_or_404(&auth, id).await?;
    let decision = request.validate::<Decision>().await?;
    let status = if decision.is_approval() {
        lang::get!("Approved. It is done as the owner asked.")
    } else {
        lang::get!("Refused. The owner can read your answer on the page of the dataset.")
    };
    reviews::decide(&Visitor::of(&auth).await?, &review, decision).await?;

    Ok(Redirect::back().with("status", status))
}

/// Lets the owner take back what nobody has decided yet.
pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let review = Review::managed_or_404(&auth, id).await?;
    reviews::take_back(&Visitor::of(&auth).await?, &review).await?;

    Ok(Redirect::back())
}
