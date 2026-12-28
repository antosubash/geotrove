use laravel::auth::Auth;
use laravel::http::NoContent;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::Value;

use crate::http::handlers::grants;
use crate::models::{Dataset, Grant, User};
use crate::policies::Visitor;

pub async fn index(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Vec<Value>>> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;

    Ok(Json(Grant::listed(dataset.id).await?))
}

/// Shares the dataset with someone, or changes when their access ends. Answers with everyone who has access.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Json<Vec<Value>>> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    grants::give(&Visitor::of(&auth).await?, &dataset, &request).await?;

    Ok(Json(Grant::listed(dataset.id).await?))
}

pub async fn destroy(auth: Auth<User>, Params((id, grant)): Params<(Uuid, i64)>) -> laravel::Result<NoContent> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    grants::take_back(&Visitor::of(&auth).await?, &dataset, grant).await?;

    Ok(NoContent)
}
