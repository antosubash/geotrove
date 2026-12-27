use laravel::auth::Auth;
use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde_json::json;

use crate::config::uploads::{Uploads, readable_size};
use crate::models::{Dataset, DatasetVersion, Grant, Status, User};
use crate::services::details::{doi, entries, keywords};
use crate::validation::{Doi, Lines, Storable};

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

/// Every field of the edit page. Its form always sends all of them.
#[laravel::input]
#[validate(anyone)]
pub struct Details {
    #[validate(required, max_length(255), Storable)]
    title: String,
    #[validate(max_length(10000), Storable)]
    description: Option<String>,
    #[validate(required, max_length(255), Storable)]
    licence: String,
    #[validate(Lines::keywords(), Storable)]
    keywords: Option<String>,
    #[validate(Lines::authors(), Storable)]
    authors: Option<String>,
    covers_from: Option<Date>,
    covers_to: Option<Date>,
    #[validate(max_length(2000), url, Storable)]
    source_url: Option<String>,
    #[validate(max_length(255), Doi, Storable)]
    source_doi: Option<String>,
}

#[laravel::auth::page(home)]
pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    let datasets = Dataset::query()
        .with(Dataset::owner)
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
                "owner": dataset.owner.name,
                "is_owner": dataset.owner_id == user.id,
            })
        })
        .collect();

    Ok(inertia::render("datasets/index", props! { datasets }))
}

pub async fn create(_user: Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render("datasets/create", props! {}))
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

pub async fn edit(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;

    Ok(inertia::render(
        "datasets/edit",
        props! {
            "dataset" => json!({
                "id": dataset.id,
                "title": dataset.title,
                "description": dataset.description,
                "licence": dataset.licence,
                "keywords": dataset.keywords,
                "authors": dataset.authors,
                "covers_from": dataset.covers_from,
                "covers_to": dataset.covers_to,
                "source_url": dataset.source_url,
                "source_doi": dataset.source_doi,
            }),
        },
    ))
}

pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let mut dataset = Dataset::managed_or_404(&auth, id).await?;
    let form = request.validate::<Details>().await?;

    // Not a rule on the field: `after_or_equal` also refuses an end date when there is no start.
    if let (Some(from), Some(to)) = (form.covers_from, form.covers_to)
        && to < from
    {
        invalid!(covers_to => "The data cannot end before it starts.");
    }

    update!(dataset {
        title: form.title,
        description: form.description.unwrap_or_default(),
        licence: form.licence,
        keywords: keywords(form.keywords.as_deref().unwrap_or_default()).join("\n"),
        authors: entries(form.authors.as_deref().unwrap_or_default()).join("\n"),
        covers_from: form.covers_from,
        covers_to: form.covers_to,
        source_url: form.source_url,
        source_doi: form.source_doi.as_deref().map(|typed| doi(typed).to_owned()),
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

    // Everyone with access may download a ready version.
    let ready = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::status.eq(Status::Ready))
        .order_by(DatasetVersion::number.desc())
        .first()
        .await?;
    let file = ready.map(|version| {
        json!({
            "id": version.id,
            "name": version.original_name,
            "size": readable_size(version.size_bytes.unsigned_abs()),
        })
    });

    // Only the owner follows an upload and its conversion, and learns why one failed.
    let latest = if is_owner {
        DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(dataset.id))
            .order_by(DatasetVersion::number.desc())
            .first()
            .await?
    } else {
        None
    };
    let latest = latest.map(|version| {
        json!({
            "status": version.status,
            "name": version.original_name,
            "reason": version.failure_reason,
        })
    });

    Ok(inertia::render(
        "datasets/show",
        props! {
            "dataset" => json!({
                "id": dataset.id,
                "title": dataset.title,
                "description": dataset.description,
                "licence": dataset.licence,
                "owner": owner.name,
                "keywords": entries(&dataset.keywords),
                "authors": entries(&dataset.authors),
                "covers_from": dataset.covers_from,
                "covers_to": dataset.covers_to,
                "source_url": dataset.source_url,
                "source_doi": dataset.source_doi,
            }),
            is_owner,
            file,
            latest,
            "upload_limit" => json!({ "max_bytes": uploads.max_bytes, "max_size": uploads.max_size() }),
            grants,
        },
    ))
}
