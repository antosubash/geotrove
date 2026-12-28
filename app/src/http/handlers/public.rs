//! The photos that everyone may use, for maps and websites elsewhere. It never matters who asks.

use laravel::axum::http::header;
use laravel::container::Inject;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::str::Uuid;

use super::images;
use super::tiles::already_has;
use crate::models::{Image, ImageSize};
use crate::policies::Visitor;
use crate::services::collections;
use crate::services::large_files::LargeFiles;

#[laravel::query]
struct Wanted {
    project: Option<String>,
}

/// Others may keep an answer, but have to ask each time whether it still holds.
const CACHE: &str = "no-cache";

pub async fn images(request: Request) -> laravel::Result<Response> {
    // What is empty or no id leads to no project, instead of to all photos. Laravel leaves out what is empty.
    let names_one = request.uri().query().is_some_and(|query| {
        let mut keys = query.split('&').map(|pair| pair.split('=').next());
        keys.any(|key| key == Some("project"))
    });
    let project = request.query::<Wanted>().await?.project;
    let project = names_one.then(|| project.and_then(|id| id.parse().ok()).unwrap_or_default());
    let (list, checksum) = collections::open_to_everyone(project).await?;
    let etag = format!("\"{checksum}\"");
    let answer = if already_has(&request, &etag) {
        Response::new(()).with_status(304)
    } else {
        Response::new(list).with_header(header::CONTENT_TYPE, "application/geo+json")
    };

    Ok(answer
        .with_header(header::CACHE_CONTROL, CACHE)
        .with_header(header::ETAG, etag))
}

pub async fn image(
    Params((id, size)): Params<(Uuid, String)>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let image = Image::seen_or_404(&Visitor::in_browser(None), id).await?;
    let size = ImageSize::named(&size).ok_or_else(|| laravel::abort(404))?;

    Ok(images::copy(&image, size, files, &request)
        .await?
        .with_header(header::CACHE_CONTROL, CACHE))
}
