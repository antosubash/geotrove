use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::json;

use crate::models::{AccessLog, Dataset, DatasetVersion, Grant, Invitation, Kind, User, ZenodoImport};
use crate::policies::{DatasetPolicy, Visitor};
use crate::services::deletions;
use crate::services::details::{self, Details};
use crate::services::imports;
use crate::services::large_files::LargeFiles;
use crate::services::map;
use crate::services::sizes::readable_size;
use crate::services::storage_use::Allowance;
use crate::services::tiles::Tiles;
use crate::services::uploads;
use crate::settings::UploadLimit;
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

impl NewDataset {
    /// Creates the dataset for the visitor. It starts private to them.
    pub async fn save(self, visitor: &Visitor) -> laravel::Result<Dataset> {
        let owner = visitor.account().ok_or_else(|| laravel::abort(403))?;

        create!(Dataset {
            owner_id: owner.id,
            title: self.title,
            description: self.description.unwrap_or_default(),
            licence: self.licence,
            created_through: visitor.token_id(),
        })
        .await
    }
}

#[laravel::auth::page(home)]
pub async fn index(user: Authenticated<User>, auth: Auth<User>) -> laravel::Result<Page> {
    let datasets = Dataset::query()
        .with(Dataset::owner)
        .filter(Dataset::own_or_shared_with(&Visitor::of(&auth).await?))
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

    let storage = Allowance::of(&user).await?.shown();

    Ok(inertia::render("datasets/index", props! { datasets, storage }))
}

pub async fn create(_user: Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render("datasets/create", props! {}))
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<NewDataset>) -> laravel::Result<Redirect> {
    let dataset = form.save(&Visitor::of(&auth).await?).await?;

    Ok(redirect!(show, dataset.id))
}

pub async fn edit(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Page> {
    let dataset = Dataset::editable_or_404(&auth, id).await?;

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
    let mut dataset = Dataset::editable_or_404(&auth, id).await?;
    let form = request.validate::<Details>().await?;

    details::save(&mut dataset, form).await?;

    Ok(redirect!(show, dataset.id))
}

#[laravel::input]
#[validate(anyone)]
pub struct Confirmation {
    #[validate(required)]
    title: String,
}

/// Deletes a dataset for good, once the owner has typed its title.
pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let form = request.validate::<Confirmation>().await?;
    // A page shows several spaces as one, so nobody can know how many to type.
    if !form.title.split_whitespace().eq(dataset.title.split_whitespace()) {
        invalid!(title => "This is not the title of the dataset.");
    }

    deletions::delete(&dataset).await?;

    Ok(redirect!(index).with("status", format!("“{}” has been deleted.", dataset.title)))
}

pub async fn show(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Page> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    let is_owner = visitor.can(DatasetPolicy::manage, &dataset).await?;
    let can_edit = visitor.can(DatasetPolicy::edit, &dataset).await?;
    let owner = User::find_or_fail(dataset.owner_id).await?;

    // Only the owner learns who else has access.
    let grants = if is_owner {
        Grant::listed(dataset.id).await?
    } else {
        Vec::new()
    };

    let invitations = if is_owner {
        Invitation::query()
            .filter(Invitation::dataset_id.eq(dataset.id) & Invitation::unanswered())
            .order_by(Invitation::email.asc())
            .get()
            .await?
    } else {
        Vec::new()
    };
    let invitations: Vec<_> = invitations
        .iter()
        .map(|invitation| {
            json!({
                "id": invitation.id,
                "email": invitation.email,
                "access_until": invitation.access_until,
                "expires_at": invitation.expires_at,
            })
        })
        .collect();

    // Everyone with access may download a ready version, unless it is withdrawn. They learn only that it is.
    let ready = DatasetVersion::newest_shown(dataset.id)
        .await?
        .filter(|version| version.kind != Kind::Images);
    let withdrawn = ready.as_ref().and_then(DatasetVersion::withdrawal);
    let ready = ready.filter(|_| withdrawn.is_none() || can_edit);
    // The owner's own visits say nothing, and `HEAD` shows nothing.
    let opened_by = visitor
        .account()
        .filter(|_| !is_owner && request.method() != Method::HEAD);
    if let Some(user) = opened_by {
        AccessLog::opened(user.id, dataset.id, ready.as_ref().map(|version| version.id)).await?;
    }
    let map = match &ready {
        Some(version) => map::of(&tiles, files, version, is_owner).await.map(|drawn| drawn.map),
        None => None,
    };
    let attachments = match &ready {
        Some(version) => imports::attachments_of(version.id).await?,
        None => Vec::new(),
    };
    let attachments: Vec<_> = attachments
        .iter()
        .map(|attachment| {
            json!({
                "id": attachment.id,
                "name": attachment.name,
                "size": readable_size(attachment.size_bytes.unsigned_abs()),
            })
        })
        .collect();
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
    // They take up the owner's storage, so the owner can discard them.
    let unfinished = if is_owner {
        uploads::unfinished(dataset.id).await?
    } else {
        Vec::new()
    };
    let unfinished: Vec<_> = unfinished
        .iter()
        .map(|version| {
            json!({
                "id": version.id,
                "name": version.original_name,
                "size": readable_size(version.size_bytes.unsigned_abs()),
            })
        })
        .collect();
    // The row stays when an import fails, so it tells that from a failed conversion.
    let is_import = match &latest {
        Some(version) => ZenodoImport::find(version.id).await?.is_some(),
        None => false,
    };
    let latest = latest.map(|version| {
        json!({
            "is_import": is_import,
            "status": version.status,
            "name": version.original_name,
            "reason": version.failure_reason,
        })
    });

    let mut shown = details::shown(&dataset, &owner);
    shown["open_to_assistants"] = is_owner.then_some(dataset.open_to_assistants).into();
    let limit = UploadLimit::current().await?.bytes();
    // Only for the owner, whose storage the files take.
    let storage = if is_owner {
        Some(Allowance::of(&owner).await?.shown())
    } else {
        None
    };

    Ok(inertia::render(
        "datasets/show",
        props! {
            "dataset" => shown,
            is_owner,
            file,
            withdrawn,
            attachments,
            map,
            latest,
            storage,
            unfinished,
            "upload_limit" => json!({ "max_bytes": limit, "max_size": readable_size(limit) }),
            grants,
            invitations,
        },
    ))
}
