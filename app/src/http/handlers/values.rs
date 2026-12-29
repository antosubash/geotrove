//! The values of a raster at a place that someone taps on the map.

use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::Value;

use crate::models::meta::MapAt;
use crate::models::{AccessLog, Dataset, DatasetVersion, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::questions;
use crate::services::tiles::Place;

/// The map of a file that has more than one.
#[laravel::query]
pub struct Named {
    variable: Option<String>,
    step: Option<String>,
}

pub async fn show(
    auth: Auth<User>,
    Params(asked): Params<(Uuid, f64, f64)>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let asker = questions::asker(&auth, &request).await?;
    read(&Visitor::of(&auth).await?, &asker, asked, files, request).await
}

/// `asker` is who the question counts for.
pub(super) async fn read(
    visitor: &Visitor,
    asker: &str,
    (id, longitude, latitude): (Uuid, f64, f64),
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let version = DatasetVersion::served_to(visitor, id).await?;
    let dataset = Dataset::seen_or_404(visitor, version.dataset_id).await?;
    questions::count(asker).await?;

    let place = Place { longitude, latitude };
    let named = request.query::<Named>().await?;
    let at = MapAt::asked(named.variable.as_deref(), named.step.as_deref()).ok_or_else(|| laravel::abort(404))?;
    let answer = questions::values(files, &version, place, at).await?;
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await?;
    }

    Ok(Json(answer))
}
