use laravel::auth::Auth;
use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::config::uploads::Uploads;
use crate::models::{Dataset, Grant, User};
use crate::validation::Storable;

#[laravel::input]
#[validate(authenticated)]
pub struct NewDataset {
    #[validate(required, max_length(255), Storable)]
    title: String,
    // Optional: Laravel turns an empty field into a missing one.
    #[validate(max_length(10000), Storable)]
    description: Option<String>,
    #[validate(required, max_length(255), Storable)]
    licence: String,
}

#[laravel::auth::page(home)]
pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    let datasets = Dataset::query()
        .filter(Dataset::visible_to(Some(&user)))
        .order_by(Dataset::created_at.desc())
        .get()
        .await?;

    let datasets: Vec<_> = datasets
        .iter()
        .map(|dataset| {
            json!({
                "id": dataset.id,
                "title": dataset.title,
                "is_owner": dataset.owner_id == user.id,
            })
        })
        .collect();

    Ok(inertia::render("datasets/index", props! { datasets }))
}

pub async fn store(user: Authenticated<User>, Valid(form): Valid<NewDataset>) -> laravel::Result<Redirect> {
    let dataset = create!(Dataset {
        owner_id: user.id,
        title: &form.title,
        description: form.description.unwrap_or_default(),
        licence: &form.licence,
    })
    .await?;

    Ok(redirect!(show, dataset.id))
}

pub async fn show(auth: Auth<User>, Params(id): Params<Uuid>, uploads: Section<Uploads>) -> laravel::Result<Page> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    let is_owner = auth.id().await? == Some(dataset.owner_id);
    let owner = User::find_or_fail(dataset.owner_id).await?;

    // Only the owner learns who else has access.
    let grants = if is_owner {
        Grant::query()
            .with(Grant::user)
            .filter(Grant::dataset_id.eq(dataset.id))
            .order_by(Grant::id.asc())
            .get()
            .await?
    } else {
        Vec::new()
    };
    let grants: Vec<_> = grants
        .iter()
        .map(|grant| {
            json!({
                "id": grant.id,
                "name": grant.user.name,
                "email": grant.user.email,
                "expires_at": grant.expires_at,
            })
        })
        .collect();

    Ok(inertia::render(
        "datasets/show",
        props! {
            "dataset" => json!({
                "id": dataset.id,
                "title": dataset.title,
                "description": dataset.description,
                "licence": dataset.licence,
                "owner": owner.name,
            }),
            is_owner,
            "upload_limit" => json!({ "max_bytes": uploads.max_bytes, "max_size": uploads.max_size() }),
            grants,
        },
    ))
}
