use geotrove_tiles::{Ramp, Style, tile_exists};
use laravel::auth::Auth;
use laravel::axum::http::header;
use laravel::container::Inject;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};

use crate::models::{DatasetVersion, Kind, Meta, Status, User};
use crate::services::large_files::LargeFiles;
use crate::services::tiles::Tiles;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RampName {
    Viridis,
    Magma,
    Grey,
}

/// What `?min=&max=&ramp=` asks for. What cannot be used is left out.
#[laravel::query]
pub struct Look {
    min: Option<f64>,
    max: Option<f64>,
    ramp: Option<RampName>,
}

pub async fn raster(
    auth: Auth<User>,
    Params((id, z, x, y)): Params<(Uuid, u8, u32, u32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let version = map_version(&auth, id, Kind::Raster, (z, x, y)).await?;
    let Meta::Raster(meta) = Meta::of(&version)? else {
        return Err(laravel::abort(404));
    };
    let look = request.query::<Look>().await?;
    let min = look.min.filter(|min| min.is_finite()).unwrap_or(meta.min);
    let max = look.max.filter(|max| max.is_finite()).unwrap_or(meta.max);
    let (min, max) = if min < max { (min, max) } else { (meta.min, meta.max) };
    let style = Style {
        min,
        max,
        ramp: match look.ramp {
            Some(RampName::Magma) => Ramp::Magma,
            Some(RampName::Grey) => Ramp::Grey,
            Some(RampName::Viridis) | None => Ramp::Viridis,
        },
        // Classes come with the style editor.
        classes: Vec::new(),
    };

    let etag = format!("\"{id}-{}-{}-{:?}\"", style.min, style.max, style.ramp);
    if already_has(&request, &etag) {
        return Ok(cached(Response::new(()).with_status(304), etag));
    }

    let response = match tiles.raster(files, &version, (z, x, y), style).await? {
        Some(png) => Response::new(png).with_header(header::CONTENT_TYPE, "image/png"),
        None => Response::new(()).with_status(204),
    };

    Ok(cached(response, etag))
}

pub async fn vector(
    auth: Auth<User>,
    Params((id, z, x, y)): Params<(Uuid, u8, u32, u32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let version = map_version(&auth, id, Kind::Vector, (z, x, y)).await?;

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

/// The version whose tile is asked for. Access comes first, so that every other answer is only for
/// people who may see the dataset.
async fn map_version(
    auth: &Auth<User>,
    id: Uuid,
    kind: Kind,
    (z, x, y): (u8, u32, u32),
) -> laravel::Result<DatasetVersion> {
    let version = DatasetVersion::visible_or_404(auth, id).await?;
    if version.status != Status::Ready {
        return Err(laravel::abort_with(409, "This dataset is not ready yet."));
    }
    if version.kind != kind || !tile_exists(z, x, y) {
        return Err(laravel::abort(404));
    }

    Ok(version)
}

/// Whether `If-None-Match` names this tag. The browser asks every time, so access is checked every time.
fn already_has(request: &Request, etag: &str) -> bool {
    request.header(header::IF_NONE_MATCH).is_some_and(|tags| {
        tags.split(',')
            .map(str::trim)
            // A proxy that compresses an answer may mark its tag as weak.
            .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
    })
}

/// Lets only the person's own browser keep the answer, and only after asking again.
fn cached(response: Response, etag: String) -> Response {
    response
        .with_header(header::CACHE_CONTROL, "private, no-cache")
        .with_header(header::ETAG, etag)
}
