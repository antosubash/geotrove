//! The photos of a collection: where they are, their copies and their originals.

use laravel::auth::Auth;
use laravel::axum::body::{Body, Bytes};
use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::http::{Download, Json, Response};
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::{Stream, try_stream};
use laravel::validation::invalid;

use super::tiles::{already_has, cached};
use crate::models::{AccessLog, Action, Dataset, DatasetKind, Image, ImageSize, User};
use crate::policies::Visitor;
use crate::services::collections;
use crate::services::large_files::LargeFiles;
use crate::services::usage;

#[laravel::input]
#[validate(anyone)]
pub struct Place {
    #[validate(required, between(-180.0, 180.0))]
    longitude: f64,
    #[validate(required, between(-90.0, 90.0))]
    latitude: f64,
}

pub async fn index(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Response> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    if dataset.kind != DatasetKind::Images {
        return Err(laravel::abort(404));
    }
    let visitor = Visitor::of(&auth).await?;
    let photos = collections::on_the_map(&visitor, &dataset).await?;
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::shown_photo(&visitor, dataset.id).await?;
    }

    Ok(Response::new(Json(photos))
        .with_header(header::CONTENT_TYPE, "application/geo+json")
        .with_header(header::CACHE_CONTROL, "private, no-cache"))
}

/// One of the copies, which hold no hidden file data.
pub async fn show(
    auth: Auth<User>,
    Params((id, size)): Params<(Uuid, String)>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let image = Image::visible_or_404(&auth, id).await?;
    let size = ImageSize::named(&size).ok_or_else(|| laravel::abort(404))?;
    if image.current_run_id.is_none() {
        return Err(laravel::abort(404));
    }

    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::shown_photo(&Visitor::of(&auth).await?, image.dataset_id).await?;
    }

    copy(&image, size, files, &request).await
}

/// Sends one of the copies to someone who may see it.
pub async fn copy(
    image: &Image,
    size: ImageSize,
    files: Inject<LargeFiles>,
    request: &Request,
) -> laravel::Result<Response> {
    let run_id = image.current_run_id.ok_or_else(|| laravel::abort(404))?;
    // A run never changes its copies. Cleaning again makes a new one.
    let etag = format!("\"{run_id}-{}\"", size.file_name());
    if already_has(request, &etag) {
        return Ok(cached(Response::new(()).with_status(304), etag));
    }
    let (length, photo) = read(files, Image::copy_key(image.version_id, image.id, run_id, size)).await?;

    Ok(cached(
        Response::new(Body::from_stream(photo))
            .with_header(header::CONTENT_TYPE, "image/jpeg")
            .with_header(header::CONTENT_LENGTH, length),
        etag,
    ))
}

/// The file as it was uploaded, to save and never to show, because nothing has checked its bytes but the converter.
pub async fn original(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let image = Image::managed_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    let user_id = auth.user().await?.ok_or_else(|| laravel::abort(404))?.id;
    let Some(key) = image.original_key else {
        return Err(laravel::abort(404));
    };

    let (length, photo) = read(files, key).await?;

    if request.method() != Method::HEAD {
        create!(AccessLog {
            user_id: user_id,
            dataset_id: image.dataset_id,
            version_id: image.version_id,
            image_id: image.id,
            action: Action::Download,
            bytes_from: 0,
            through: visitor.through().way(),
            token_id: visitor.token_id(),
            robot: usage::by_robot(),
        })
        .await?;
    }

    Ok(Response::new(Download::try_stream(image.name, photo))
        .with_header(header::CONTENT_LENGTH, length)
        .with_header(header::CACHE_CONTROL, "private, no-store"))
}

pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let image = Image::checkable_or_404(&auth, id).await?;
    let place = request.validate::<Place>().await?;
    // Cameras without a fix write this, and the converter counts it as no place too.
    if place.longitude == 0.0 && place.latitude == 0.0 {
        invalid!(latitude => lang::get!("Nothing is at 0, 0 but sea. Choose the place of the photo."));
    }

    collections::place(&Visitor::of(&auth).await?, &image, place.longitude, place.latitude).await?;

    Ok(redirect!(super::datasets::show, image.dataset_id))
}

/// The size and the bytes of a stored file. A photo has at most 100 MB, so access is not checked again while it is sent.
pub async fn read(
    files: Inject<LargeFiles>,
    key: String,
) -> laravel::Result<(u64, impl Stream<Item = laravel::Result<Bytes>> + Send + 'static)> {
    let size = files
        .size(&key)
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("{key} is missing in the storage")))?;
    let mut file = files.read(&key, 0..size).await?;

    let chunks = try_stream! {
        while let Some(chunk) = file.next().await {
            yield chunk?;
        }
    };

    Ok((size, chunks))
}
