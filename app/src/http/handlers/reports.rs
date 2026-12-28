//! Reports about photos: anyone who sees a photo sends one, and those who check the collection decide.

use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::models::{Dataset, Image, ImageReport, Reason, User};
use crate::policies::Visitor;
use crate::services::language;
use crate::services::large_files::LargeFiles;
use crate::services::reports::{self, Choice, New};
use crate::validation::Storable;

/// Something else in the address counts as left out.
#[laravel::query]
struct Wanted {
    dataset: Option<Uuid>,
}

pub async fn index(auth: Auth<User>, request: Request) -> laravel::Result<Page> {
    let visitor = Visitor::of(&auth).await?;
    // Of one collection, or of all if this person does not check that one.
    let dataset = match request.query::<Wanted>().await?.dataset {
        Some(id) => {
            Dataset::query()
                .filter(Dataset::id.eq(id) & Dataset::edited_by(&visitor))
                .first()
                .await?
        }
        None => None,
    };

    Ok(inertia::render(
        "reports/index",
        props! {
            "waiting" => reports::count_waiting(&visitor, dataset.as_ref()).await?,
            "reports" => reports::list(&visitor, dataset.as_ref().map(|dataset| dataset.id)).await?,
            "dataset" => dataset.map(|dataset| json!({ "id": dataset.id, "title": dataset.title })),
        },
    ))
}

/// What this person has reported and what became of it, without the photos: they may be hidden since.
pub async fn mine(auth: Auth<User>) -> laravel::Result<Page> {
    let reports = reports::sent_by(&Visitor::of(&auth).await?).await?;

    Ok(inertia::render("reports/mine", props! { reports }))
}

#[laravel::input]
#[validate(anyone)]
pub struct Report {
    #[validate(required)]
    reason: Option<Reason>,
    #[validate(max_length(1000), Storable)]
    note: Option<String>,
    /// Someone without an account can leave it to learn what becomes of the report.
    #[validate(email, max_length(255))]
    email: Option<String>,
}

pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let image = Image::visible_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    let form = request.validate::<Report>().await?;
    let reason = form.reason.ok_or_else(|| laravel::abort(422))?;
    let status = if reports::report(
        &visitor,
        &image,
        New {
            reason,
            note: form.note.as_deref(),
            email: form.email.as_deref(),
            language: language::of_request(&request).await?,
            network: request.ip_network(),
        },
    )
    .await?
    {
        lang::get!("Others do not see the photo until someone has looked at it.")
    } else {
        lang::get!("The people who check this collection will look at it.")
    };

    Ok(Redirect::back().with("status", status))
}

#[laravel::input]
#[validate(anyone)]
pub struct Decision {
    #[validate(required)]
    decision: Option<Choice>,
    /// The copy that the person has looked at.
    #[validate(uuid)]
    run: Option<Uuid>,
}

pub async fn decide(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let report = ImageReport::decidable_or_404(&auth, id).await?;
    let form = request.validate::<Decision>().await?;
    let choice = form.decision.ok_or_else(|| laravel::abort(422))?;
    reports::decide(&Visitor::of(&auth).await?, &report, choice, form.run, &files).await?;

    Ok(Redirect::back())
}
