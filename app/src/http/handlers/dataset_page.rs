//! Builds the page of one dataset. Each part of the page is one prop with an object, built by one function here and
//! drawn by one component in `resources/js/components/dataset-page/`.

use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::feature;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::{datasets, exports, shared_links};
use crate::models::{
    AccessLog, Dataset, DatasetKind, DatasetVersion, Favourite, Kind, Meta, Status, User, ZenodoImport,
};
use crate::policies::{DatasetPolicy, Visitor};
use crate::services::access_requests;
use crate::services::catalog;
use crate::services::collections;
use crate::services::contact;
use crate::services::details;
use crate::services::features;
use crate::services::imports;
use crate::services::large_files::LargeFiles;
use crate::services::questions;
use crate::services::reasons;
use crate::services::shares::Shares;
use crate::services::showcase;
use crate::services::sizes::readable_size;
use crate::services::stac;
use crate::services::storage_use::Allowance;
use crate::services::tiles::Tiles;
use crate::services::usage;
use crate::services::{facts, map, openness, originals, presentations, reports, reviews, uploads, versions};
use crate::settings::{self, Reviewers, UploadLimit};

/// What this person is to the dataset.
struct Rights {
    visitor: Visitor,
    is_owner: bool,
    can_edit: bool,
    /// Whether they also get withdrawn versions.
    reads_in_full: bool,
}

impl Rights {
    async fn of(auth: &Auth<User>, dataset: &Dataset) -> laravel::Result<Self> {
        let visitor = Visitor::of(auth).await?;
        let is_owner = visitor.can(DatasetPolicy::manage, dataset).await?;
        let can_edit = visitor.can(DatasetPolicy::edit, dataset).await?;
        let in_full = Dataset::id.eq(dataset.id) & Dataset::read_in_full_by(&visitor);
        let reads_in_full = can_edit || Dataset::query().filter(in_full).exists().await?;

        Ok(Self {
            visitor,
            is_owner,
            can_edit,
            reads_in_full,
        })
    }
}

/// The page of a dataset with one of the versions that this person may see.
pub async fn of(
    auth: &Auth<User>,
    dataset: Dataset,
    latest: Option<Value>,
    version: Option<DatasetVersion>,
    tiles: &Tiles,
    files: Inject<LargeFiles>,
    request: &Request,
) -> laravel::Result<Page> {
    let rights = Rights::of(auth, &dataset).await?;
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let mut shares = Shares::of(&rights.visitor, &dataset).await?;

    // Everyone with access may download a ready version, unless it is withdrawn. They learn only that it is.
    let withdrawn = version.as_ref().and_then(DatasetVersion::withdrawal);
    if withdrawn.is_none() {
        name_in_shared_links(&dataset).await?;
    }
    let ready = version.as_ref().filter(|_| withdrawn.is_none() || rights.reads_in_full);
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        let version_id = ready.as_ref().map(|version| version.id);
        AccessLog::opened(&rights.visitor, Some(&request.ip_network()), &dataset, version_id).await?;
    }

    let mut dataset_shown = details::shown(&dataset, &owner);
    dataset_shown["open_to_assistants"] = rights.is_owner.then_some(dataset.open_to_assistants).into();
    let project = shares.project.take();

    Ok(inertia::render(
        "datasets/show",
        props! {
            "dataset" => dataset_shown,
            project,
            "presentations" => showcase::showing(&rights.visitor, &dataset).await?,
            "viewer" => viewer(&rights, &dataset).await?,
            "versions" => history(&rights, &dataset, version.as_ref(), ready).await?,
            "file" => file(&rights, ready, withdrawn, tiles, files).await?,
            "uploads" => upload(&rights, &dataset, &owner, latest).await?,
            "owner" => for_owner(&rights, &dataset, shares).await?,
            "programs" => programs(&rights.visitor, &dataset).await?,
            "embed" => embed(&dataset).await?,
            "usage" => totals_for(&rights, &dataset).await?,
        },
    ))
}

/// What this person may do here.
async fn viewer(rights: &Rights, dataset: &Dataset) -> laravel::Result<Value> {
    Ok(json!({
        "is_owner": rights.is_owner,
        "can_edit": rights.can_edit,
        "is_favourite": is_favourite(&rights.visitor, dataset).await?,
        "can_contact": contact::is_offered_to(&rights.visitor, dataset).await?,
        // For whoever can have a map: an account with a verified address, and a file that a map can draw.
        "can_map": rights.visitor.account().is_some() && presentations::addable(&rights.visitor, dataset).await?.is_some(),
        "opened_until": dataset.opened_until(&rights.visitor).await?,
        "reviews": reviews::waits_for(&rights.visitor, dataset).await?,
    }))
}

/// The version on the page, all that this person may see, and what releasing it would open.
async fn history(
    rights: &Rights,
    dataset: &Dataset,
    shown: Option<&DatasetVersion>,
    ready: Option<&DatasetVersion>,
) -> laravel::Result<Value> {
    let all = versions::listed(dataset.id, &rights.visitor).get().await?;
    let all: Vec<_> = all
        .iter()
        .map(|version| listed(version, rights.reads_in_full))
        .collect();
    let shown = match shown {
        Some(version) => {
            let mut shown = listed(version, rights.reads_in_full);
            shown["address"] = route!(datasets::version, dataset.id, version.number)?.into();
            Some(shown)
        }
        None => None,
    };
    let to_release = match ready {
        Some(version) if rights.can_edit && version.released_at.is_none() && version.withdrawn_at.is_none() => {
            Some(openness::contents(version).await?)
        }
        _ => None,
    };

    // Who has to look at it before that, and what became of it.
    let review = match ready.filter(|_| rights.can_edit) {
        Some(version) => reviews::last(dataset, Some(version)).await?,
        None => None,
    };
    let reviewed_by = if to_release.is_some() && dataset.is_meant_for_everyone() {
        reviews::reviewers().await?
    } else {
        None
    };

    Ok(json!({
        "shown": shown,
        "all": all,
        "to_release": to_release,
        "reviewed_by": reviewed_by.as_ref().map(Reviewers::group),
        "review": review,
    }))
}

/// What the version on the page holds: the file, what came with it and the map. Nothing of a withdrawn one for those
/// who may not edit the dataset.
async fn file(
    rights: &Rights,
    ready: Option<&DatasetVersion>,
    withdrawn: Option<Value>,
    tiles: &Tiles,
    files: Inject<LargeFiles>,
) -> laravel::Result<Value> {
    let map = match ready {
        Some(version) => map::of(tiles, files, version, rights.can_edit)
            .await
            .map(|drawn| drawn.map),
        None => None,
    };
    let attachments = match ready {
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
    let ready = ready.map(|version| {
        // Nothing while the file is not ready, or if its facts cannot be read, which the map says.
        let facts = Meta::of(version).ok().map(|meta| facts::of(&meta));
        json!({
            "id": version.id,
            // A table has no map to say what it is.
            "kind": version.kind,
            "name": version.original_name,
            "size": readable_size(version.size_bytes.unsigned_abs()),
            // Rasters have none, nor do files from before tables were kept.
            "has_table": questions::layers(version).is_ok(),
            "uploaded_at": version.created_at,
            "facts": facts,
            "exports": exports::offered(version),
        })
    });

    Ok(json!({ "ready": ready, "withdrawn": withdrawn, "attachments": attachments, "map": map }))
}

/// What uploading a file needs, and what became of the newest one. Empty but for the limit for those who may not edit.
async fn upload(rights: &Rights, dataset: &Dataset, owner: &User, latest: Option<Value>) -> laravel::Result<Value> {
    let unfinished = if rights.can_edit {
        unfinished(dataset).await?
    } else {
        Vec::new()
    };
    // An editor's files take the owner's storage too, but how much is left is only for the owner to know.
    let storage = if rights.is_owner {
        Some(Allowance::of(owner).await?.shown())
    } else {
        None
    };
    let limit = UploadLimit::current().await?.bytes();

    Ok(json!({
        "latest": latest,
        "storage": storage,
        "unfinished": unfinished,
        "limit": { "max_bytes": limit, "max_size": readable_size(limit) },
    }))
}

/// Who else gets to see the dataset, which only its owner is told.
async fn for_owner(rights: &Rights, dataset: &Dataset, shares: Shares) -> laravel::Result<Option<Value>> {
    if !rights.is_owner {
        return Ok(None);
    }

    Ok(Some(json!({
        "seen_by": shares.seen_by,
        "agreed_access": shares.agreed_access,
        "public_from": shares.public_from,
        "on_request": shares.on_request,
        "review": reviews::last(dataset, None).await?,
        "grants": shares.grants,
        "groups": shares.groups,
        "invitations": shares.invitations,
    })))
}

/// Where QGIS and other programs find the data. The addresses of a dataset give its newest released version, which need
/// not be the one on the page, and nothing while that one is withdrawn.
async fn programs(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Option<Value>> {
    let needs_token = !Visitor::in_browser(None).can(DatasetPolicy::view, dataset).await?;
    // An administrator's hour opens nothing to a token, so there is no way for a program.
    if needs_token && dataset.opened_until(visitor).await?.is_some() {
        return Ok(None);
    }
    let Some(newest) = DatasetVersion::newest_offered(dataset.id).await? else {
        return Ok(None);
    };
    // Nothing if its facts cannot be read, which the map says.
    let Ok(meta) = Meta::of(&newest) else {
        return Ok(None);
    };
    let home = stac::home();
    let (kind, address, zoom) = match newest.kind {
        Kind::Images | Kind::Table => return Ok(None),
        Kind::Raster => ("raster", format!("{home}/api/datasets/{}/wmts", dataset.id), None),
        Kind::Vector if !features::layers(&newest)?.is_empty() => {
            ("features", format!("{home}/api/datasets/{}/features", dataset.id), None)
        }
        // A file from before its shapes could be served has map tiles only. QGIS has to be told their levels.
        Kind::Vector => {
            let Some(extent) = meta.extent() else {
                return Ok(None);
            };
            (
                "tiles",
                format!("{home}/api/versions/{}/vector/{{z}}/{{x}}/{{y}}", newest.id),
                Some([extent.minzoom, extent.maxzoom]),
            )
        }
    };

    Ok(Some(
        json!({ "kind": kind, "address": address, "zoom": zoom, "needs_token": needs_token }),
    ))
}

/// The address of its map for other websites, which only a public dataset with a file to show has.
async fn embed(dataset: &Dataset) -> laravel::Result<Option<String>> {
    // Photos have a map of their own.
    if dataset.kind == DatasetKind::Images
        || !Visitor::in_browser(None).can(DatasetPolicy::view, dataset).await?
        || DatasetVersion::newest_offered(dataset.id)
            .await?
            .is_none_or(|newest| newest.kind == Kind::Table)
    {
        return Ok(None);
    }

    Ok(Some(format!("{}/embed/datasets/{}", stac::home(), dataset.id)))
}

/// How often the dataset was used: everyone who opens a public one is told, and the owner of any, who can also see each
/// month.
async fn totals_for(rights: &Rights, dataset: &Dataset) -> laravel::Result<Option<Value>> {
    if !rights.is_owner && !Visitor::in_browser(None).can(DatasetPolicy::view, dataset).await? {
        return Ok(None);
    }
    let usage::Totals { opens, downloads } = usage::totals(dataset.id).await?;

    Ok(Some(
        json!({ "opens": opens, "downloads": downloads, "by_month": rights.is_owner }),
    ))
}

/// Names the dataset in shared links, if guests can read its details here too.
async fn name_in_shared_links(dataset: &Dataset) -> laravel::Result<()> {
    if !Visitor::in_browser(None).can(DatasetPolicy::find, dataset).await? {
        return Ok(());
    }

    shared_links::name(&dataset.title, &dataset.description);

    Ok(())
}

/// What the page says about a version. Of a withdrawn one, others learn only that it is.
fn listed(version: &DatasetVersion, reads_in_full: bool) -> Value {
    let is_open = version.withdrawn_at.is_none() || reads_in_full;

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
pub async fn collection(auth: &Auth<User>, dataset: &Dataset, request: &Request) -> laravel::Result<Page> {
    let rights = Rights::of(auth, dataset).await?;
    let Rights {
        ref visitor,
        is_owner,
        can_edit,
        ..
    } = rights;
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let shares = Shares::of(visitor, dataset).await?;
    name_in_shared_links(dataset).await?;
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(visitor, Some(&request.ip_network()), dataset, None).await?;
    }

    let is_favourite = is_favourite(visitor, dataset).await?;
    let can_contact = contact::is_offered_to(visitor, dataset).await?;
    // Only those who may upload follow an upload and its conversion.
    let latest = followed(auth, dataset).await?;
    let photos = collections::summary(visitor, dataset).await?;
    let reports = reports::count_waiting(visitor, Some(dataset)).await?;
    let originals_ending = if is_owner {
        originals::ending(dataset).await?
    } else {
        None
    };

    let review = if is_owner {
        reviews::last(dataset, None).await?
    } else {
        None
    };
    let reviews = reviews::waits_for(visitor, dataset).await?;
    let usage = totals_for(&rights, dataset).await?;

    Ok(inertia::render(
        "datasets/collection",
        props! {
            "dataset" => details::shown(dataset, &owner),
            is_owner,
            can_edit,
            is_favourite,
            can_contact,
            "report_form" => reports::form(visitor, can_edit).await?,
            reports,
            reviews,
            review,
            photos,
            "keep_originals" => is_owner.then_some(dataset.keep_originals),
            originals_ending,
            "uploads" => upload(&rights, dataset, &owner, latest).await?,
            usage,
            "project" => shares.project,
            "seen_by" => shares.seen_by,
            "agreed_access" => shares.agreed_access,
            "public_from" => shares.public_from,
            "on_request" => shares.on_request,
            "grants" => shares.grants,
            "groups" => shares.groups,
            "invitations" => shares.invitations,
        },
    ))
}

/// The page of a dataset for someone who can find it but not open it: its details, its released versions, and whom to
/// ask. Never the name, the content or the place of a file, nor a note about it.
pub async fn found(visitor: &Visitor, dataset: &Dataset, number: Option<i32>) -> laravel::Result<Page> {
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let versions = versions::released(dataset.id).get().await?;
    let shown = match number {
        Some(number) => Some(
            versions
                .iter()
                .find(|version| version.number == number)
                .ok_or_else(|| laravel::abort(404))?,
        ),
        None => versions.first(),
    };
    if shown.is_none_or(|version| version.withdrawn_at.is_none()) {
        name_in_shared_links(dataset).await?;
    }
    let kind = catalog::shown(&Visitor::in_browser(None), &[dataset.id])
        .await?
        .remove(&dataset.id)
        .map(|version| version.kind);
    let all = versions
        .iter()
        .map(|version| released(dataset, version))
        .collect::<laravel::Result<Vec<_>>>()?;
    let shown = shown.map(|version| released(dataset, version)).transpose()?;
    let contact = feature::value(settings::help_contact).await?;
    // Whether this person can ask for access, and what they have to accept.
    let mut asking = json!(access_requests::standing(visitor, dataset).await?);
    asking["terms"] = json!(dataset.terms);

    Ok(inertia::render(
        "datasets/found",
        props! {
            "dataset" => details::shown(dataset, &owner),
            kind,
            "versions" => json!({ "shown": shown, "all": all }),
            "asking" => asking,
            "contact" => contact.as_ref().map(settings::HelpContact::text),
        },
    ))
}

/// What everyone learns about a version of a dataset that they can only find.
fn released(dataset: &Dataset, version: &DatasetVersion) -> laravel::Result<Value> {
    let is_open = version.withdrawn_at.is_none();

    Ok(json!({
        "number": version.number,
        "size": is_open.then(|| readable_size(version.size_bytes.unsigned_abs())),
        "released_at": version.released_at,
        "withdrawn_at": version.withdrawn_at,
        "address": route!(datasets::version, dataset.id, version.number)?,
    }))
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
pub async fn followed(auth: &Auth<User>, dataset: &Dataset) -> laravel::Result<Option<Value>> {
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

    // Also of a table that is ready, whose columns may be places after all. Not of a withdrawn one, because choosing
    // would serve the file again.
    let is_table = version.kind == Kind::Table && version.status == Status::Ready && version.withdrawn_at.is_none();
    let columns = version
        .columns_to_choose()
        .filter(|_| is_table || version.status == Status::Failed);

    Ok(Some(json!({
            "id": version.id,
            // To choose longitude and latitude from, for a table that made no points.
            "points_from": columns,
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
