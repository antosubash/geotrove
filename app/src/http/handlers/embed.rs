//! The map of a public dataset, for other websites. It never matters who asks.

use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::http::Response;
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::view::{View, view};
use serde_json::{Value, json};

use super::{tiles, values as page_values};
use crate::models::{AccessLog, Dataset, DatasetKind, DatasetVersion};
use crate::policies::Visitor;
use crate::services::language::{self, Language};
use crate::services::large_files::LargeFiles;
use crate::services::map;
use crate::services::stac;
use crate::services::tiles::Tiles;

#[laravel::query]
struct Wanted {
    lang: Option<String>,
}

fn anyone() -> Visitor {
    Visitor::in_browser(None)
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
    let asked = request.query::<Wanted>().await?.lang;
    let language = match asked.as_deref().and_then(Language::from_code) {
        Some(language) => language,
        None => language::of_the_institute().await?,
    };
    lang::set_locale(language.code());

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

    Ok(view(
        "embed",
        data! { title => dataset.title, page => page.to_string() },
    ))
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
) -> laravel::Result<Response> {
    let asker = format!("network:{}", request.ip_network());
    let answer = page_values::read(&anyone(), &asker, asked, files, request).await?;

    Ok(Response::new(answer).with_header(header::CACHE_CONTROL, "private, no-cache"))
}
