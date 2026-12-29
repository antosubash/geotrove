use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::pagination;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::models::{Review, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::presentations;
use crate::services::reviews::{self, Decision};
use crate::services::tiles::Tiles;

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

/// The draft of a map, a story or a dashboard that waits for this person, as a guest would get it. A dataset that waits has
/// its own page.
pub async fn show(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Page> {
    let review = Review::decidable_or_404(&auth, id).await?;
    let (presentation, content, review) = reviews::draft_in(&review).await?;
    let guest = Visitor::in_browser(None);
    let sources = presentations::sources(&guest, &content).await?;
    let maps = presentations::maps(&guest, &content, &tiles, &files).await?;
    let photos = presentations::photos(&guest, &content).await?;

    Ok(inertia::render(
        "reviews/show",
        props! {
            review,
            "presentation" => json!({ "id": presentation.id, "kind": presentation.kind }),
            content,
            sources,
            maps,
            photos,
        },
    ))
}

pub async fn decide(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let review = Review::decidable_or_404(&auth, id).await?;
    let is_about_draft = review.presentation_id.is_some();
    let decision = request.validate::<Decision>().await?;
    let status = if decision.is_approval() {
        lang::get!("Approved. It is done as the owner asked.")
    } else {
        lang::get!("Refused. The owner can read your answer.")
    };
    reviews::decide(&Visitor::of(&auth).await?, &review, decision).await?;

    // The page of a draft is gone with the decision.
    let next = if is_about_draft {
        redirect!(index)
    } else {
        Redirect::back()
    };

    Ok(next.with("status", status))
}

/// Lets the owner take back what nobody has decided yet.
pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let review = Review::managed_or_404(&auth, id).await?;
    reviews::take_back(&Visitor::of(&auth).await?, &review).await?;

    Ok(Redirect::back())
}
