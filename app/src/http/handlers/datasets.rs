use std::collections::{HashMap, HashSet};

use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::http::handlers::exports;
use crate::models::{AccessLog, Dataset, DatasetKind, DatasetVersion, Favourite, Meta, Status, User, ZenodoImport};
use crate::policies::{DatasetPolicy, Through, Visitor};
use crate::services::collections;
use crate::services::contact;
use crate::services::deletions;
use crate::services::details::{self, Details};
use crate::services::imports;
use crate::services::large_files::LargeFiles;
use crate::services::questions;
use crate::services::reasons;
use crate::services::shares::Shares;
use crate::services::sizes::readable_size;
use crate::services::storage_use::Allowance;
use crate::services::tiles::Tiles;
use crate::services::{facts, map, openness, originals, reports, uploads, versions};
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

    Ok(datasets
        .iter()
        .map(|dataset| {
            json!({
                "id": dataset.id,
                "title": dataset.title,
                "owner": dataset.owner.name,
                "is_owner": dataset.owner_id == user_id,
                "state": states.remove(&dataset.id),
            })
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
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    if dataset.kind == DatasetKind::Images {
        return collection(&auth, &dataset, &request).await;
    }
    let latest = followed(&auth, &dataset).await?;
    let newest = DatasetVersion::newest_shown(dataset.id).await?;

    page_of(&auth, dataset, latest, newest, &tiles, files, &request).await
}

/// The same page with the version of this number, whose address never changes.
pub async fn version(
    auth: Auth<User>,
    Params((id, number)): Params<(Uuid, i32)>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Page> {
    let dataset = Dataset::visible_or_404(&auth, id).await?;
    let latest = followed(&auth, &dataset).await?;
    let version = versions::listed(dataset.id, &Visitor::of(&auth).await?)
        .filter(DatasetVersion::number.eq(number))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    page_of(&auth, dataset, latest, Some(version), &tiles, files, &request).await
}

/// The page of a dataset with one of the versions that this person may see.
async fn page_of(
    auth: &Auth<User>,
    dataset: Dataset,
    latest: Option<Value>,
    version: Option<DatasetVersion>,
    tiles: &Tiles,
    files: Inject<LargeFiles>,
    request: &Request,
) -> laravel::Result<Page> {
    let visitor = Visitor::of(auth).await?;
    let is_owner = visitor.can(DatasetPolicy::manage, &dataset).await?;
    let can_edit = visitor.can(DatasetPolicy::edit, &dataset).await?;
    let owner = User::find_or_fail(dataset.owner_id).await?;

    let shares = Shares::of(&visitor, &dataset).await?;

    let is_favourite = is_favourite(&visitor, &dataset).await?;
    let can_contact = contact::is_offered_to(&visitor, &dataset).await?;

    let versions = versions::listed(dataset.id, &visitor).get().await?;
    let versions: Vec<_> = versions.iter().map(|version| listed(version, can_edit)).collect();
    let shown_version = match &version {
        Some(version) => {
            let mut shown = listed(version, can_edit);
            shown["address"] = route!(self::version, dataset.id, version.number)?.into();
            Some(shown)
        }
        None => None,
    };

    // Everyone with access may download a ready version, unless it is withdrawn. They learn only that it is.
    let withdrawn = version.as_ref().and_then(DatasetVersion::withdrawal);
    if withdrawn.is_none() {
        name_in_shared_links(&dataset).await?;
    }
    let ready = version.filter(|_| withdrawn.is_none() || can_edit);
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        let version_id = ready.as_ref().map(|version| version.id);
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, version_id).await?;
    }
    let to_release = match &ready {
        Some(version) if can_edit && version.released_at.is_none() && version.withdrawn_at.is_none() => {
            Some(openness::contents(version).await?)
        }
        _ => None,
    };
    let map = match &ready {
        Some(version) => map::of(tiles, files, version, can_edit).await.map(|drawn| drawn.map),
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
        // Nothing while the file is not ready, or if its facts cannot be read, which the map says.
        let facts = Meta::of(&version).ok().map(|meta| facts::of(&meta));
        json!({
            "id": version.id,
            "name": version.original_name,
            "size": readable_size(version.size_bytes.unsigned_abs()),
            // Rasters have none, nor do files from before tables were kept.
            "has_table": questions::layers(&version).is_ok(),
            "uploaded_at": version.created_at,
            "facts": facts,
            "exports": exports::offered(&version),
        })
    });

    let unfinished = if can_edit {
        unfinished(&dataset).await?
    } else {
        Vec::new()
    };
    // An editor's files take the owner's storage too, but how much is left is only for the owner to know.
    let storage = if is_owner {
        Some(Allowance::of(&owner).await?.shown())
    } else {
        None
    };

    let mut shown = details::shown(&dataset, &owner);
    shown["open_to_assistants"] = is_owner.then_some(dataset.open_to_assistants).into();

    Ok(inertia::render(
        "datasets/show",
        props! {
            "dataset" => shown,
            is_owner,
            can_edit,
            is_favourite,
            can_contact,
            "project" => shares.project,
            "seen_by" => shares.seen_by,
            "agreed_access" => shares.agreed_access,
            "public_from" => shares.public_from,
            "opened_until" => dataset.opened_until(&visitor).await?,
            file,
            withdrawn,
            attachments,
            map,
            latest,
            storage,
            unfinished,
            "version" => shown_version,
            versions,
            to_release,
            "upload_limit" => upload_limit().await?,
            "grants" => shares.grants,
            "groups" => shares.groups,
            "invitations" => shares.invitations,
        },
    ))
}

/// Puts the title and the description into the head of the page, where a chat or a social network finds them for a
/// link. Only if guests can open the dataset, whoever asks: a page that its owner saves or forwards tells nothing.
async fn name_in_shared_links(dataset: &Dataset) -> laravel::Result<()> {
    if !Visitor::in_browser(None).can(DatasetPolicy::view, dataset).await? {
        return Ok(());
    }

    let mut page = Head::new().title(&dataset.title);
    let description = dataset.description.squish();
    if !description.is_empty() {
        page = page.description(description.limit(200));
    }
    head::merge(page);

    Ok(())
}

/// What the page says about a version. Of a withdrawn one, others learn only that it is.
fn listed(version: &DatasetVersion, can_edit: bool) -> Value {
    let is_open = version.withdrawn_at.is_none() || can_edit;

    json!({
        "number": version.number,
        "name": is_open.then_some(&version.original_name),
        "size": is_open.then(|| readable_size(version.size_bytes.unsigned_abs())),
        "released_at": version.released_at,
        "withdrawn_at": version.withdrawn_at,
        "change_note": version.change_note.as_ref().filter(|_| is_open),
        "checksum": version.checksum.as_ref().filter(|_| is_open),
    })
}

/// The page of a collection of photos, with those that this person may see.
async fn collection(auth: &Auth<User>, dataset: &Dataset, request: &Request) -> laravel::Result<Page> {
    let visitor = Visitor::of(auth).await?;
    let is_owner = visitor.can(DatasetPolicy::manage, dataset).await?;
    let can_edit = visitor.can(DatasetPolicy::edit, dataset).await?;
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let shares = Shares::of(&visitor, dataset).await?;
    name_in_shared_links(dataset).await?;
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(&visitor, Some(&request.ip_network()), dataset, None).await?;
    }

    let is_favourite = is_favourite(&visitor, dataset).await?;
    let can_contact = contact::is_offered_to(&visitor, dataset).await?;
    // Only those who may upload follow an upload and its conversion.
    let latest = followed(auth, dataset).await?;
    let photos = collections::summary(&visitor, dataset).await?;
    let reports = reports::count_waiting(&visitor, Some(dataset)).await?;
    let unfinished = if can_edit {
        unfinished(dataset).await?
    } else {
        Vec::new()
    };
    let (storage, originals_ending) = if is_owner {
        (
            Some(Allowance::of(&owner).await?.shown()),
            originals::ending(dataset).await?,
        )
    } else {
        (None, None)
    };

    Ok(inertia::render(
        "datasets/collection",
        props! {
            "dataset" => details::shown(dataset, &owner),
            is_owner,
            can_edit,
            is_favourite,
            can_contact,
            "report_form" => reports::form(&visitor, can_edit).await?,
            reports,
            photos,
            "keep_originals" => is_owner.then_some(dataset.keep_originals),
            originals_ending,
            latest,
            storage,
            unfinished,
            "upload_limit" => upload_limit().await?,
            "project" => shares.project,
            "seen_by" => shares.seen_by,
            "agreed_access" => shares.agreed_access,
            "public_from" => shares.public_from,
            "grants" => shares.grants,
            "groups" => shares.groups,
            "invitations" => shares.invitations,
        },
    ))
}

/// Nothing for those who keep no favourites, such as guests.
async fn is_favourite(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Option<bool>> {
    match visitor.account() {
        Some(user) => Favourite::is_marked(user.id, dataset.id).await.map(Some),
        None => Ok(None),
    }
}

/// The newest version, for those who may upload: they follow its conversion, and learn why one failed.
///
/// Read this before the file or the photos. The page asks again until this says `ready`, so if the conversion ended
/// between the two reads, it would stop with the content of a moment ago.
async fn followed(auth: &Auth<User>, dataset: &Dataset) -> laravel::Result<Option<Value>> {
    if Visitor::of(auth).await?.can(DatasetPolicy::edit, dataset).await? {
        latest(dataset).await
    } else {
        Ok(None)
    }
}

/// The newest version, whatever became of it.
async fn latest(dataset: &Dataset) -> laravel::Result<Option<Value>> {
    let version = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id))
        .order_by(DatasetVersion::number.desc())
        .first()
        .await?;

    let Some(version) = version else {
        return Ok(None);
    };
    // The row stays when an import fails, so it tells that from a failed conversion.
    let is_import = ZenodoImport::find(version.id).await?.is_some();

    Ok(Some(json!({
            "is_import": is_import,
            "status": version.status,
            "name": version.original_name,
            "reason": version.failure_reason.as_deref().map(reasons::in_readers_language),
            // What an archive held besides new photos.
            "duplicates": count(&version, "duplicates"),
            "skipped": count(&version, "skipped"),
    })))
}

/// The uploads that take up the owner's storage without having arrived, so that they can be given up.
async fn unfinished(dataset: &Dataset) -> laravel::Result<Vec<Value>> {
    let versions = uploads::unfinished(dataset.id).await?;

    Ok(versions
        .iter()
        .map(|version| {
            json!({
                "id": version.id,
                "name": version.original_name,
                "size": readable_size(version.size_bytes.unsigned_abs()),
            })
        })
        .collect())
}

fn count(version: &DatasetVersion, name: &str) -> Option<u64> {
    version.meta.as_ref()?.get(name)?.as_u64()
}

async fn upload_limit() -> laravel::Result<Value> {
    let limit = UploadLimit::current().await?.bytes();

    Ok(json!({ "max_bytes": limit, "max_size": readable_size(limit) }))
}
