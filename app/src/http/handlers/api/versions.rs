use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::models::{Dataset, DatasetVersion, User};
use crate::policies::Visitor;

/// How an upload and its conversion are going.
pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Value>> {
    let version = DatasetVersion::fillable_or_404(&auth, id).await?;

    // An assistant may follow the upload it started, but learns nothing about the file before the
    // owner lets assistants read the dataset. A reason for a failure can hold parts of the file.
    let may_read = Dataset::query()
        .filter(Dataset::id.eq(version.dataset_id) & Dataset::visible_to(&Visitor::of(&auth).await?))
        .exists()
        .await?;
    if !may_read {
        return Ok(Json(json!({ "id": version.id, "status": version.status })));
    }

    let mut described = version.described();
    described["failure_reason"] = version.failure_reason.into();

    Ok(Json(described))
}
