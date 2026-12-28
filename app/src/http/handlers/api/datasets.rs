use laravel::auth::{Auth, Authorizable};
use laravel::axum::http::Method;
use laravel::http::Created;
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::http::handlers::datasets::NewDataset;
use crate::models::{AccessLog, Dataset, User};
use crate::policies::{DatasetPolicy, Visitor};
use crate::services::details::{self, Details};
use crate::services::tokens::{SHARE, WRITE};

const PER_PAGE: u64 = 50;

pub async fn index(auth: Auth<User>) -> laravel::Result<Json<Paginator<Value>>> {
    let datasets = Dataset::query()
        .with(Dataset::owner)
        .filter(Dataset::visible_to(&Visitor::of(&auth).await?))
        .order_by(Dataset::created_at.desc())
        .order_by(Dataset::id.desc())
        .paginate(PER_PAGE)
        .await?;

    Ok(Json(datasets.map(|dataset| details::listed(&dataset))))
}

pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Json<Value>> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    let (shown, version_id) = described(&auth, &dataset).await?;
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        let visitor = Visitor::of(&auth).await?;
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, version_id).await?;
    }

    Ok(Json(shown))
}

/// Answers with the id alone: an assistant may not read back what it has created until the owner allows it.
pub async fn store(auth: Auth<User>, Valid(form): Valid<NewDataset>) -> laravel::Result<Created<Value>> {
    let dataset = form.save(&Visitor::of(&auth).await?).await?;

    Ok(Created(json!({ "id": dataset.id })))
}

/// Changes the fields that are sent, and leaves the others.
pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Json<Value>> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let mut dataset = Dataset::editable_or_404(&auth, id).await?;
    let form = request.validate::<Details>().await?;
    let visitor = Visitor::of(&auth).await?;
    details::save(&visitor, &mut dataset, form).await?;
    let (shown, version_id) = described(&auth, &dataset).await?;
    AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, version_id).await?;

    Ok(Json(shown))
}

/// The answer, and the version in it.
async fn described(auth: &Auth<User>, dataset: &Dataset) -> laravel::Result<(Value, Option<Uuid>)> {
    let visitor = Visitor::of(auth).await?;
    let details::Described {
        mut shown,
        version,
        may_edit,
    } = details::described(&visitor, dataset).await?;
    shown["can_edit"] = (auth.token_can(WRITE).await? && may_edit).into();
    shown["can_share"] = (auth.token_can(SHARE).await? && visitor.can(DatasetPolicy::manage, dataset).await?).into();

    Ok((shown, version.map(|version| version.id)))
}
