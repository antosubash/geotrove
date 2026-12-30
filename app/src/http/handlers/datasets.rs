use std::collections::{HashMap, HashSet};

use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::http::handlers::catalog::{card, shown_for};
use crate::http::handlers::dataset_page;
use crate::models::{AccessLog, Dataset, DatasetKind, DatasetVersion, Favourite, Status, User};
use crate::policies::{DatasetPolicy, Through, Visitor};
use crate::services::collections;
use crate::services::deletions;
use crate::services::details::{self, Details};
use crate::services::drafts::Offer;
use crate::services::large_files::LargeFiles;
use crate::services::storage_use::Allowance;
use crate::services::tiles::Tiles;
use crate::services::versions;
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
    /// Data, unless the form says otherwise.
    kind: Option<DatasetKind>,
    /// For photos only: they show people and places, so someone has to have thought about it.
    #[serde(default)]
    rights_confirmed: bool,
}

impl NewDataset {
    /// Creates the dataset for the visitor. It starts private to them.
    pub async fn save(self, visitor: &Visitor) -> laravel::Result<Dataset> {
        let owner = visitor.account().ok_or_else(|| laravel::abort(403))?;
        let kind = self.kind.unwrap_or(DatasetKind::Data);
        let is_collection = kind == DatasetKind::Images;
        if is_collection && matches!(visitor.through(), Through::Assistant(_)) {
            invalid!(kind => lang::get!("Only a person can say that photos may be uploaded. Create the collection in the browser."));
        }
        if is_collection && !collections::is_choice(&self.licence) {
            invalid!(licence => collections::refusal());
        }
        if is_collection && !self.rights_confirmed {
            invalid!(rights_confirmed => lang::get!("Confirm that you may upload these photos."));
        }

        create!(Dataset {
            owner_id: owner.id,
            kind: kind,
            rights_confirmed_at: is_collection.then(laravel::now),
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
    let visitor = Visitor::of(&auth).await?;
    let datasets = Dataset::query()
        .with(Dataset::owner)
        .filter(Dataset::own_or_shared_with(&visitor))
        .order_by(Dataset::created_at.desc())
        .get()
        .await?;
    // Only what the person may see now, so that a mark says nothing about a dataset that has closed since.
    let favourites = Dataset::query()
        .with(Dataset::owner)
        .filter(Dataset::id.is_in(Favourite::datasets_of(user.id).await?))
        .filter(Dataset::visible_to(&visitor))
        .order_by(Dataset::created_at.desc())
        .get()
        .await?;

    let datasets = listed_datasets(&datasets, &visitor, user.id).await?;
    let favourites = listed_datasets(&favourites, &visitor, user.id).await?;

    let storage = Allowance::of(&user).await?.shown();

    Ok(inertia::render(
        "datasets/index",
        props! { datasets, favourites, storage },
    ))
}

async fn listed_datasets(datasets: &[Dataset], visitor: &Visitor, user_id: u64) -> laravel::Result<Vec<Value>> {
    let mut states = states(datasets, visitor).await?;
    let shown = shown_for(visitor, datasets).await?;
    let ids: Vec<_> = datasets.iter().map(|dataset| dataset.id).collect();
    let public: HashSet<_> = Dataset::query()
        .filter(Dataset::id.is_in(ids))
        .filter(Dataset::visible_to(&Visitor::in_browser(None)))
        .get()
        .await?
        .into_iter()
        .map(|dataset| dataset.id)
        .collect();

    Ok(datasets
        .iter()
        .map(|dataset| {
            // The lists hold only what the visitor may open.
            let mut listed = card(dataset, &shown, true);
            listed["is_owner"] = json!(dataset.owner_id == user_id);
            listed["is_public"] = json!(public.contains(&dataset.id));
            listed["state"] = json!(states.remove(&dataset.id));
            listed
        })
        .collect())
}

/// What a list says about the file of each dataset, if anything is wrong or still going on. As on the dataset's
/// page, only who may edit it learns of an upload or a conversion, and everyone with access that a file is withdrawn.
async fn states(datasets: &[Dataset], visitor: &Visitor) -> laravel::Result<HashMap<Uuid, &'static str>> {
    let ids: Vec<_> = datasets.iter().map(|dataset| dataset.id).collect();
    let editable: HashSet<_> = Dataset::query()
        .filter(Dataset::id.is_in(ids.clone()))
        .filter(Dataset::edited_by(visitor))
        .get()
        .await?
        .into_iter()
        .map(|dataset| dataset.id)
        .collect();
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.is_in(ids))
        .order_by(DatasetVersion::number.asc())
        .get()
        .await?;
    // The newest of each dataset comes last, and so stays.
    let newest: HashMap<_, _> = versions.iter().map(|version| (version.dataset_id, version)).collect();
    let ready: HashMap<_, _> = versions
        .iter()
        // As `DatasetVersion::shown`: what is not released is nothing to tell about.
        .filter(|version| version.status == Status::Ready && version.released_at.is_some())
        .map(|version| (version.dataset_id, version))
        .collect();

    Ok(datasets
        .iter()
        .filter_map(|dataset| {
            let unfinished = newest.get(&dataset.id).filter(|_| editable.contains(&dataset.id));
            let state = match unfinished.map(|version| &version.status) {
                Some(Status::Importing) => "importing",
                Some(Status::Uploading) => "uploading",
                Some(Status::Converting) => "converting",
                Some(Status::Failed) => "failed",
                Some(Status::Ready) | None => ready.get(&dataset.id)?.withdrawn_at.map(|_| "withdrawn")?,
            };
            Some((dataset.id, state))
        })
        .collect())
}

pub async fn create(_user: Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "datasets/create",
        props! { "photo_licences" => collections::choices() },
    ))
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<NewDataset>) -> laravel::Result<Redirect> {
    let dataset = form.save(&Visitor::of(&auth).await?).await?;

    Ok(redirect!(show, dataset.id))
}

pub async fn edit(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Page> {
    let dataset = Dataset::editable_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, None).await?;
    }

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
            "drafts" => Offer::of(&dataset).await?,
            // Nothing for data, whose licence is typed.
            "photo_licences" => (dataset.kind == DatasetKind::Images).then(collections::choices),
            // An editor cannot change the one of a collection, because that can open photos to everyone.
            "can_change_licence" => dataset.kind != DatasetKind::Images || visitor.can(DatasetPolicy::manage, &dataset).await?,
        },
    ))
}

pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let mut dataset = Dataset::editable_or_404(&auth, id).await?;
    let form = request.validate::<Details>().await?;

    details::save(&Visitor::of(&auth).await?, &mut dataset, form).await?;

    Ok(redirect!(show, dataset.id))
}

#[laravel::input]
#[validate(anyone)]
pub struct Confirmation {
    #[validate(required)]
    confirmation: String,
}

/// Deletes a dataset for good, once the owner has typed `delete`. A short word, because people also do this on a
/// phone, where a long title is hard to type.
pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let form = request.validate::<Confirmation>().await?;
    deletions::confirm(&form.confirmation)?;
    deletions::delete(&dataset).await?;

    Ok(redirect!(index).with(
        "status",
        lang::get!("“:title” has been deleted.", title = dataset.title),
    ))
}

pub async fn show(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Page> {
    let visitor = Visitor::of(&auth).await?;
    let dataset = Dataset::found_or_404(&visitor, id).await?;
    if !visitor.can(DatasetPolicy::view, &dataset).await? {
        return dataset_page::found(&visitor, &dataset, None).await;
    }
    if dataset.kind == DatasetKind::Images {
        return dataset_page::collection(&auth, &dataset, &request).await;
    }
    let latest = dataset_page::followed(&auth, &dataset).await?;
    let newest = DatasetVersion::newest_shown(dataset.id).await?;

    dataset_page::of(&auth, dataset, latest, newest, &tiles, files, &request).await
}

/// The same page with the version of this number, whose address never changes.
pub async fn version(
    auth: Auth<User>,
    Params((id, number)): Params<(Uuid, i32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Page> {
    let visitor = Visitor::of(&auth).await?;
    let dataset = Dataset::found_or_404(&visitor, id).await?;
    if !visitor.can(DatasetPolicy::view, &dataset).await? {
        return dataset_page::found(&visitor, &dataset, Some(number)).await;
    }
    let latest = dataset_page::followed(&auth, &dataset).await?;
    let version = versions::listed(dataset.id, &visitor)
        .filter(DatasetVersion::number.eq(number))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    dataset_page::of(&auth, dataset, latest, Some(version), &tiles, files, &request).await
}
