//! The style editor, and saving what it made.

use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::json;

use crate::models::{AccessLog, Dataset, DatasetVersion, Kind, Meta, Status, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::map;
use crate::services::styles::{self, StyleForm};
use crate::services::tiles::MapFile;
use crate::services::tiles::Tiles;

pub async fn edit(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Page> {
    let version = styled_version(&auth, id).await?;
    let dataset = Dataset::find_or_fail(version.dataset_id).await?;
    let Some(drawn) = map::of(&tiles, files, &version, false).await else {
        return Err(laravel::abort_with(
            409,
            lang::get!("This file cannot be shown on a map."),
        ));
    };
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        let visitor = Visitor::of(&auth).await?;
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await?;
    }

    Ok(inertia::render(
        "datasets/style",
        props! {
            "dataset" => json!({ "id": dataset.id, "title": dataset.title }),
            "map" => drawn.map,
            "own_style" => drawn.own_style,
            "dropped" => drawn.dropped,
            "unread" => drawn.unread,
        },
    ))
}

pub async fn update(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    tiles: Inject<Tiles>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let version = styled_version(&auth, id).await?;
    let form = request.validate::<StyleForm>().await?;
    let by = auth.id().await?.ok_or_else(|| laravel::abort(404))?;
    let meta = Meta::of(&version)?;
    // Which colours a raster takes is only in its file, so this waits for it.
    let colouring = match meta {
        Meta::Raster(_) => Some(tiles.colouring(files, &MapFile::first(&version)?).await?),
        Meta::Vector(_) | Meta::Table(_) => None,
    };

    styles::save(
        &Visitor::of(&auth).await?,
        &version,
        &form.into_style(&meta, colouring)?,
        by,
    )
    .await?;

    Ok(redirect!(edit, version.id))
}

pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let version = styled_version(&auth, id).await?;

    styles::forget(&Visitor::of(&auth).await?, &version).await?;

    Ok(redirect!(edit, version.id))
}

/// The version whose style is being changed. Access comes first.
async fn styled_version(auth: &Auth<User>, id: Uuid) -> laravel::Result<DatasetVersion> {
    let version = DatasetVersion::editable_or_404(auth, id).await?;
    // Neither has a map to style.
    if matches!(version.kind, Kind::Images | Kind::Table) {
        return Err(laravel::abort(404));
    }
    if version.status != Status::Ready {
        return Err(laravel::abort_with(409, lang::get!("This dataset is not ready yet.")));
    }

    Ok(version)
}
