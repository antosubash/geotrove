use laravel::auth::{Auth, Authorizable};
use laravel::http::Created;
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::http::handlers::datasets::NewDataset;
use crate::models::{Dataset, User};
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

    Ok(Json(datasets.map(|dataset| {
        json!({
            "id": dataset.id,
            "title": dataset.title,
            "licence": dataset.licence,
            "owner": dataset.owner.name,
        })
    })))
}

pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Value>> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;

    Ok(Json(described(&auth, &dataset).await?))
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
    details::save(&mut dataset, form).await?;

    Ok(Json(described(&auth, &dataset).await?))
}

async fn described(auth: &Auth<User>, dataset: &Dataset) -> laravel::Result<Value> {
    let visitor = Visitor::of(auth).await?;
    let details::Described {
        mut shown, may_edit, ..
    } = details::described(&visitor, dataset).await?;
    shown["can_edit"] = (auth.token_can(WRITE).await? && may_edit).into();
    shown["can_share"] = (auth.token_can(SHARE).await? && visitor.can(DatasetPolicy::manage, dataset).await?).into();

    Ok(shown)
}
