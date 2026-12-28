use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::models::{AccessLog, Dataset, DatasetVersion, User};
use crate::policies::Visitor;
use crate::services::versions;

/// How an upload and its conversion are going.
pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Json<Value>> {
    let version = DatasetVersion::fillable_or_404(&auth, id).await?;

    // An assistant may follow the upload it started, but learns nothing about a file that it may not see: the owner
    // has not let it read the dataset, or others can open that and the file waits for its release. A reason for a
    // failure can hold parts of the file.
    let visitor = Visitor::of(&auth).await?;
    let may_read = DatasetVersion::query()
        .filter(DatasetVersion::id.eq(version.id) & DatasetVersion::visible_to(&visitor))
        .exists()
        .await?;
    if !may_read {
        return Ok(Json(json!({ "id": version.id, "status": version.status })));
    }
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        let dataset = Dataset::find_or_fail(version.dataset_id).await?;
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await?;
    }

    let mut described = version.described();
    described["failure_reason"] = version.failure_reason.into();

    Ok(Json(described))
}

/// Gives a version that was looked at to everyone who sees the dataset. An assistant may not edit a dataset that
/// others can find, so it cannot do this there.
pub async fn release(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Json<Value>> {
    let version = DatasetVersion::editable_or_404(&auth, id).await?;

    let visitor = Visitor::of(&auth).await?;
    let released = versions::release(&visitor, &version).await?;
    let dataset = Dataset::find_or_fail(version.dataset_id).await?;
    AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await?;

    Ok(Json(released.described()))
}
