use laravel::auth::Auth;
use laravel::axum::http::{Method, header};
use laravel::http::Response;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{AccessLog, Dataset, DatasetKind, DatasetVersion, Kind, Meta, User};
use crate::policies::Visitor;
use crate::services::styles::{self, Fitted};
use crate::services::wmts;

/// The WMTS description of the newest released version of a raster. Like STAC it does not fall back to an earlier
/// version when the newest one is withdrawn.
pub async fn wmts(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Response> {
    let visitor = Visitor::of(&auth).await?;
    let dataset = Dataset::seen_or_404(&visitor, id).await?;
    let newest = match DatasetVersion::newest_offered(dataset.id).await? {
        Some(newest) if dataset.kind == DatasetKind::Data => newest,
        _ => return Err(laravel::abort(404)),
    };
    let version = DatasetVersion::served_to(&visitor, newest.id).await?;
    if version.kind != Kind::Raster {
        return Err(laravel::abort(404));
    }
    let meta = Meta::of(&version)?;
    let Meta::Raster(raster) = &meta else {
        return Err(laravel::Error::msg("a raster version has the facts of another kind"));
    };
    // As on the dataset page: what the file cannot show of a saved style is left out.
    let (Fitted { style, .. }, _) = styles::fitted(&version, &meta, None).await;
    let description = wmts::describe(&dataset, &version, raster, style.as_ref());
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await?;
    }

    Ok(Response::new(description).with_header(header::CONTENT_TYPE, "application/xml"))
}
