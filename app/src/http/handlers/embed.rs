//! The map of a public dataset, and maps, stories and dashboards for everyone, for other websites. It never matters who
//! asks.

use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::http::Response;
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::view::{View, view};
use serde_json::{Value, json};

use super::{tiles, values as page_values};
use crate::models::{AccessLog, Dataset, DatasetKind, DatasetVersion, Presentation};
use crate::policies::Visitor;
use crate::services::language::{self, Language};
use crate::services::large_files::LargeFiles;
use crate::services::map;
use crate::services::presentations;
use crate::services::stac;
use crate::services::tiles::Tiles;

#[laravel::query]
struct Wanted {
    lang: Option<String>,
}

fn anyone() -> Visitor {
    Visitor::in_browser(None)
}

/// Puts the frame in the language that its address names, or else in that of the institute.
pub(super) async fn set_language(request: &Request) -> laravel::Result<()> {
    let asked = request.query::<Wanted>().await?.lang;
    let language = match asked.as_deref().and_then(Language::from_code) {
        Some(language) => language,
        None => language::of_the_institute().await?,
    };
    lang::set_locale(language.code());

    Ok(())
}

/// The frame, whose script draws what the page holds.
fn framed(title: &str, page: Value) -> View {
    view("embed", data! { title => title, page => page.to_string() })
}

pub async fn show(
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<View> {
    let visitor = anyone();
    let dataset = Dataset::seen_or_404(&visitor, id).await?;
    // Photos have a map of their own, at `/public`.
    if dataset.kind == DatasetKind::Images {
        return Err(laravel::abort(404));
    }
    set_language(&request).await?;

    let newest = DatasetVersion::newest_shown(dataset.id).await?;
    let withdrawn = newest.as_ref().is_some_and(|version| version.withdrawn_at.is_some());
    let ready = newest.filter(|_| !withdrawn);
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        let version_id = ready.as_ref().map(|version| version.id);
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, version_id).await?;
    }
    let map: Option<Value> = match &ready {
        Some(version) => map::of(&tiles, files, version, false).await.map(|drawn| drawn.map),
        None => None,
    };
    let page = json!({
        "title": dataset.title,
        "link": format!("{}/datasets/{}", stac::home(), dataset.id),
        "map": map,
        "withdrawn": withdrawn,
    });

    Ok(framed(&dataset.title, page))
}

/// What is published, as a guest gets it.
pub async fn presentation(
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<View> {
    let visitor = anyone();
    let presentation = Presentation::visible_or_own_or_404(&visitor, id).await?;
    let content = presentations::shown_to(&visitor, &presentation).await?;
    let content = content.ok_or_else(|| laravel::abort(404))?;
    set_language(&request).await?;

    let page = json!({
        "presentation": { "id": presentation.id, "kind": presentation.kind },
        "title": content.title,
        "link": format!("{}/presentations/{}", stac::home(), presentation.id),
        "sources": presentations::sources(&visitor, &content).await?,
        "maps": presentations::maps(&visitor, &content, &tiles, &files).await?,
        "photos": presentations::photos(&visitor, &content).await?,
        "content": content,
    });

    Ok(framed(&content.title, page))
}

pub async fn raster(
    Params(tile): Params<(Uuid, u8, u32, u32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    tiles::raster_for(&anyone(), tile, tiles, files, request).await
}

pub async fn vector(
    Params(tile): Params<(Uuid, u8, u32, u32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    tiles::vector_for(&anyone(), tile, tiles, files, request).await
}

pub async fn values(
    Params(asked): Params<(Uuid, f64, f64)>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    set_language(&request).await?;
    let asker = format!("network:{}", request.ip_network());

    page_values::read(&anyone(), &asker, asked, files, request).await
}
