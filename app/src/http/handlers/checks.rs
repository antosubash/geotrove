//! Where the owner and the editors of a collection look at each photo and say which may be shown.

use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::http::Response;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::json;

use crate::models::{Dataset, DatasetKind, Image, User};
use crate::policies::{DatasetPolicy, Visitor};
use crate::services::checking::{self, Show};
use crate::services::covering;
use crate::services::large_files::LargeFiles;
use crate::services::originals;

/// Something else in the address counts as left out.
#[laravel::query]
struct Wanted {
    show: Option<Show>,
    /// How many photos at the start of the list the person has stepped over.
    skip: Option<u64>,
}

pub async fn index(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Page> {
    let dataset = Dataset::editable_or_404(&auth, id).await?;
    if dataset.kind != DatasetKind::Images {
        return Err(laravel::abort(404));
    }
    let visitor = Visitor::of(&auth).await?;
    let wanted = request.query::<Wanted>().await?;
    let (show, skip) = (wanted.show.unwrap_or_default(), wanted.skip.unwrap_or(0));

    Ok(inertia::render(
        "datasets/check",
        props! {
            "dataset" => json!({ "id": dataset.id, "title": dataset.title, "keep_originals": dataset.keep_originals }),
            "is_owner" => visitor.can(DatasetPolicy::manage, &dataset).await?,
            show,
            skip,
            "counts" => checking::counts(&visitor, &dataset).await?,
            "photos" => checking::list(&visitor, &dataset, show, skip).await?,
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct Check {
    /// The run whose copy was on the screen.
    #[validate(required)]
    run: Option<Uuid>,
}

pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Response> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let image = Image::checkable_or_404(&auth, id).await?;
    let form = request.validate::<Check>().await?;
    let run_id = form.run.ok_or_else(|| laravel::abort(422))?;
    checking::check(&Visitor::of(&auth).await?, &image, run_id).await?;

    Ok(Response::new(()).with_status(204))
}

#[laravel::input]
#[validate(anyone)]
pub struct Places {
    /// The run whose copy was on the screen.
    #[validate(required)]
    run: Option<Uuid>,
    /// None for a photo that failed, to try it again.
    #[validate(present, max_items(100))]
    areas: Vec<Vec<f64>>,
}

pub async fn cover(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Response> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let image = Image::checkable_or_404(&auth, id).await?;
    let form = request.validate::<Places>().await?;
    let run_id = form.run.ok_or_else(|| laravel::abort(422))?;
    let mut areas = Vec::new();
    for area in form.areas {
        match <[f64; 4]>::try_from(area) {
            Ok(edges) if covering::is_inside(&edges) => areas.push(edges),
            _ => invalid!(areas => lang::get!("Each place needs its left, top, right and bottom edge, from 0 to 1.")),
        }
    }
    checking::cover_more(&Visitor::of(&auth).await?, &image, run_id, &areas).await?;

    Ok(Response::new(()).with_status(204))
}

pub async fn withhold(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    set_withheld(&auth, id, true).await
}

pub async fn show_again(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    set_withheld(&auth, id, false).await
}

/// Only the owner may do this. An editor can withhold the photo.
pub async fn destroy(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Response> {
    let image = Image::managed_or_404(&auth, id).await?;
    checking::delete(&Visitor::of(&auth).await?, &image, &files).await?;

    Ok(Response::new(()).with_status(204))
}

#[laravel::input]
#[validate(anyone)]
pub struct Originals {
    keep: bool,
}

/// Whether the originals of checked photos stay. No assistant can say that for the owner.
pub async fn keep_originals(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    if dataset.kind != DatasetKind::Images {
        return Err(laravel::abort(404));
    }
    let form = request.validate::<Originals>().await?;
    originals::keep(&Visitor::of(&auth).await?, id, form.keep).await?;

    Ok(redirect!(super::datasets::show, id))
}

async fn set_withheld(auth: &Auth<User>, id: Uuid, is_withheld: bool) -> laravel::Result<Response> {
    let image = Image::checkable_or_404(auth, id).await?;
    let visitor = Visitor::of(auth).await?;
    checking::withhold(&visitor, &image, is_withheld, Dataset::edited_by(&visitor)).await?;

    Ok(Response::new(()).with_status(204))
}
