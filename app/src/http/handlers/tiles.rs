use geotrove_tiles::{Class, Ramp, Style, tile_exists};
use laravel::auth::Auth;
use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::http::Response;
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::meta::MapAt;
use crate::models::{AccessLog, DatasetVersion, Kind, Meta, RampName, User};
use crate::policies::Visitor;
use crate::services::hex_sha256;
use crate::services::large_files::LargeFiles;
use crate::services::styles::{MOST, rgb};
use crate::services::tiles::{MapFile, Tiles};

/// What `?min=&max=&ramp=&hidden=` asks for. What cannot be used is left out. `?classes=` is `value:rrggbb`
/// with commas between, and is refused if it says anything else.
#[laravel::query]
pub struct Look {
    min: Option<f64>,
    max: Option<f64>,
    ramp: Option<RampName>,
    hidden: Option<f64>,
    classes: Option<String>,
    variable: Option<String>,
    step: Option<String>,
}

pub async fn raster(
    auth: Auth<User>,
    Params(tile): Params<(Uuid, u8, u32, u32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    raster_for(&Visitor::of(&auth).await?, tile, tiles, files, request).await
}

pub(super) async fn raster_for(
    visitor: &Visitor,
    (id, z, x, y): (Uuid, u8, u32, u32),
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let version = map_version(visitor, &request, id, Kind::Raster, (z, x, y)).await?;
    let Meta::Raster(meta) = Meta::of(&version)? else {
        return Err(laravel::abort(404));
    };
    let look = request.query::<Look>().await?;
    // Never another map than the one asked for.
    let at = MapAt::asked(look.variable.as_deref(), look.step.as_deref()).ok_or_else(|| laravel::abort(404))?;
    let map = MapFile::of(&version, &meta, at).ok_or_else(|| laravel::abort(404))?;
    let range = meta.range(at);
    let min = look.min.filter(|min| min.is_finite()).unwrap_or(range.0);
    let max = look.max.filter(|max| max.is_finite()).unwrap_or(range.1);
    let (min, max) = if min < max { (min, max) } else { range };
    let style = Style {
        min,
        max,
        ramp: look.ramp.map(Ramp::from).unwrap_or_default(),
        classes: match &look.classes {
            Some(text) => {
                classes(text).ok_or_else(|| laravel::abort_with(422, lang::get!("These classes cannot be drawn.")))?
            }
            None => Vec::new(),
        },
        hidden: look.hidden.filter(|hidden| hidden.is_finite()),
    };

    // Short, however many classes there are.
    let drawn = format!(
        "{}-{}-{:?}-{:?}-{:?}",
        style.min, style.max, style.ramp, style.classes, style.hidden
    );
    let etag = format!("\"{id}-{}-{}-{}\"", at.variable, at.step, hex_sha256(&drawn));
    if already_has(&request, &etag) {
        return Ok(cached(Response::new(()).with_status(304), etag));
    }

    let response = match tiles.raster(files, &map, (z, x, y), style).await? {
        Some(png) => Response::new(png).with_header(header::CONTENT_TYPE, "image/png"),
        None => Response::new(()).with_status(204),
    };

    Ok(cached(response, etag))
}

pub async fn vector(
    auth: Auth<User>,
    Params(tile): Params<(Uuid, u8, u32, u32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    vector_for(&Visitor::of(&auth).await?, tile, tiles, files, request).await
}

pub(super) async fn vector_for(
    visitor: &Visitor,
    (id, z, x, y): (Uuid, u8, u32, u32),
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let version = map_version(visitor, &request, id, Kind::Vector, (z, x, y)).await?;

    // A version never changes once it is ready, so its id stands for every tile at its address.
    let etag = format!("\"{id}\"");
    if already_has(&request, &etag) {
        return Ok(cached(Response::new(()).with_status(304), etag));
    }

    let response = match tiles.vector(files, &version, (z, x, y)).await? {
        Some((tile, encoding)) => {
            let response = Response::new(tile).with_header(header::CONTENT_TYPE, "application/vnd.mapbox-vector-tile");
            match encoding {
                Some(encoding) => response.with_header(header::CONTENT_ENCODING, encoding),
                None => response,
            }
        }
        None => Response::new(()).with_status(204),
    };

    Ok(cached(response, etag))
}

fn classes(text: &str) -> Option<Vec<Class>> {
    let classes: Vec<Class> = text
        .split(',')
        .take(MOST + 1)
        .map(|class| {
            let (value, colour) = class.split_once(':')?;
            let value: f64 = value.parse().ok().filter(|value: &f64| value.is_finite())?;

            Some(Class {
                value,
                colour: rgb(colour)?,
            })
        })
        .collect::<Option<_>>()?;

    (classes.len() <= MOST).then_some(classes)
}

/// The version whose tile is asked for. Access comes first, so that every other answer is only for
/// people who may see the dataset.
async fn map_version(
    visitor: &Visitor,
    request: &Request,
    id: Uuid,
    kind: Kind,
    (z, x, y): (u8, u32, u32),
) -> laravel::Result<DatasetVersion> {
    let version = DatasetVersion::served_to(visitor, id).await?;
    if version.kind != kind || !tile_exists(z, x, y) {
        return Err(laravel::abort(404));
    }
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::drawn(visitor, &version).await?;
    }

    Ok(version)
}

/// Whether `If-None-Match` names this tag. The browser asks every time, so access is checked every time.
pub(super) fn already_has(request: &Request, etag: &str) -> bool {
    request.header(header::IF_NONE_MATCH).is_some_and(|tags| {
        tags.split(',')
            .map(str::trim)
            // A proxy that compresses an answer may mark its tag as weak.
            .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
    })
}

/// Lets only the person's own browser keep the answer, and only after asking again.
pub(super) fn cached(response: Response, etag: String) -> Response {
    response
        .with_header(header::CACHE_CONTROL, "private, no-cache")
        .with_header(header::ETAG, etag)
}
