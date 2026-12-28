//! The values of a raster at a place that someone taps on the map.

use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::Value;

use crate::models::{AccessLog, Dataset, DatasetVersion, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::questions;
use crate::services::tiles::Place;

pub async fn show(
    auth: Auth<User>,
    Params((id, longitude, latitude)): Params<(Uuid, f64, f64)>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let version = DatasetVersion::served_or_refused(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    let dataset = Dataset::seen_or_404(&visitor, version.dataset_id).await?;
    questions::count_from(&auth, &request).await?;

    let place = Place { longitude, latitude };
    let answer = questions::values(files, &version, place).await?;
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await?;
    }

    Ok(Json(answer))
}
