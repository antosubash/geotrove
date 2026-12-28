use laravel::axum::http::header;
use laravel::feature;
use laravel::http::Response;
use laravel::prelude::*;

use crate::http::handlers::tiles::{already_has, cached};
use crate::services::institute_brand;
use crate::settings;

/// The institute's logo, for everyone: it stands on the sign-in page and in emails.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let logo = feature::value(settings::institute_logo)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let etag = format!("\"{}\"", logo.hash);
    if already_has(&request, &etag) {
        return Ok(cached(Response::new(()).with_status(304), etag));
    }
    let png = institute_brand::picture(&logo.hash)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(cached(
        Response::new(png).with_header(header::CONTENT_TYPE, "image/png"),
        etag,
    ))
}
