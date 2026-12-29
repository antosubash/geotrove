//! The small picture that stands for a dataset in a list.

use laravel::auth::Auth;
use laravel::axum::http::header;
use laravel::container::Inject;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::str::Uuid;

use super::images;
use super::tiles::{already_has, cached};
use crate::models::{DatasetVersion, ImageSize, User};
use crate::policies::Visitor;
use crate::services::collections;
use crate::services::large_files::LargeFiles;
use crate::services::pictures::{Picture, Pictures};
use crate::services::tiles::Tiles;

/// The map of a version, or the first photo of the collection that it belongs to. A list shows many of them, so none
/// counts as an opening, and none is written into the access log.
pub async fn show(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    pictures: Inject<Pictures>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let visitor = Visitor::of(&auth).await?;
    let version = match DatasetVersion::served_to(&visitor, id).await {
        Ok(version) => version,
        Err(error) if error.status() == 404 => {
            // An archive of photos is served to nobody.
            let photo = collections::cover(&visitor, id).await?.ok_or(error)?;

            return images::copy(&photo, ImageSize::Small, files, &request).await;
        }
        Err(error) => return Err(error),
    };

    let picture = Picture::of(version).await?;
    let etag = picture.etag();
    if already_has(&request, &etag) {
        return Ok(cached(Response::new(()).with_status(304), etag));
    }
    let response = match pictures.draw(tiles, files, picture).await? {
        Some(png) => Response::new(png).with_header(header::CONTENT_TYPE, "image/png"),
        None => Response::new(()).with_status(204),
    };

    Ok(cached(response, etag))
}
