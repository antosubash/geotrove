//! Reports about photos of all collections. An administrator looks at the photo only here, and the log of its owner says so.

use laravel::auth::Auth;
use laravel::axum::body::Body;
use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::http::Response;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};

use crate::http::handlers::images;
use crate::models::{Image, ImageReport, ImageSize, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::reports::{self, Choice};

pub async fn index(auth: Auth<User>) -> laravel::Result<Page> {
    let (waiting, reports) = reports::overseen(&Visitor::of(&auth).await?).await?;

    Ok(inertia::render("admin/reports", props! { waiting, reports }))
}

/// The covered copy, and never the original.
pub async fn image(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let report = ImageReport::overseen_or_404(&auth, id).await?;
    // `HEAD` shows nothing.
    if request.method() == Method::HEAD {
        return Ok(Response::new(()));
    }
    let image = reports::open(&Visitor::of(&auth).await?, &report).await?;
    let run_id = image.current_run_id.ok_or_else(|| laravel::abort(404))?;
    let key = Image::copy_key(image.version_id, image.id, run_id, ImageSize::Full);
    let (length, photo) = images::read(files, key).await?;

    Ok(Response::new(Body::from_stream(photo))
        .with_header(header::CONTENT_TYPE, "image/jpeg")
        .with_header(header::CONTENT_LENGTH, length)
        // Every look at it is one line in the log, so no copy stays behind.
        .with_header(header::CACHE_CONTROL, "private, no-store"))
}

/// What becomes of the collection is up to those who check it, so an administrator chooses between these two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Judgement {
    Keep,
    Withhold,
}

#[laravel::input]
#[validate(anyone)]
pub struct Decision {
    #[validate(required)]
    decision: Option<Judgement>,
    /// The copy that the administrator has looked at.
    #[validate(uuid)]
    run: Option<Uuid>,
}

pub async fn decide(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Redirect> {
    let report = ImageReport::overseen_or_404(&auth, id).await?;
    let form = request.validate::<Decision>().await?;
    let choice = match form.decision.ok_or_else(|| laravel::abort(422))? {
        Judgement::Keep => Choice::Keep,
        Judgement::Withhold => Choice::Withhold,
    };
    reports::decide(&Visitor::of(&auth).await?, &report, choice, form.run, &files).await?;

    Ok(Redirect::back())
}
