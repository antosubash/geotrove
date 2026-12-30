use laravel::auth::Auth;
use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, header};
use laravel::http::NoContent;
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{Dataset, DatasetKind, DatasetVersion, Status, User};
use crate::policies::{Through, Visitor};
use crate::services::large_files::{LargeFiles, PART_SIZE};
use crate::services::sizes::readable_size;
use crate::services::uploads::{self, Announced};
use crate::services::versions;
use crate::settings::UploadLimit;
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct NewUpload {
    #[validate(required, max_length(255), Storable)]
    name: String,
    #[validate(required)]
    size: u64,
    /// Everyone who can see the dataset reads it once the version is released.
    #[validate(max_length(1000), Storable)]
    change_note: Option<String>,
}

/// Announces a file. Its parts follow through `update`, in any order.
pub async fn store(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::fillable_or_404(&auth, id).await?;
    let form = request.validate::<NewUpload>().await?;

    let Some(kind) = uploads::kind_of(dataset.kind, &form.name) else {
        let photo = [".jpg", ".jpeg"]
            .iter()
            .any(|ending| form.name.to_ascii_lowercase().ends_with(ending));
        invalid!(name => match dataset.kind {
            DatasetKind::Data if photo => lang::get!("This is a photo. To add photos, create a new dataset and choose Photos"),
            DatasetKind::Data => lang::get!(
                "This kind of file does not work here. Upload a GeoTIFF, NetCDF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON, CSV, Excel (.xlsx) or OpenDocument (.ods) file"
            ),
            DatasetKind::Images if photo => lang::get!("Put your photos in a zip archive and upload that"),
            DatasetKind::Images => lang::get!("Upload a zip archive of JPEG photos"),
        });
    };
    if form.size == 0 {
        invalid!(size => lang::get!("This file is empty"));
    }
    let limit = UploadLimit::current().await?.bytes();
    if form.size > limit {
        invalid!(size => lang::get!("Files can be at most :size", size = readable_size(limit)));
    }

    if form.change_note.is_none() && versions::needs_note(&dataset).await? {
        invalid!(change_note => lang::get!("Say what has changed since the last version."));
    }

    let file = Announced {
        name: &form.name,
        size: i64::try_from(form.size)?,
        change_note: form.change_note.as_deref(),
        needs_release: is_assistant(&auth).await?,
    };
    let version = uploads::start(&files, &Visitor::of(&auth).await?, &dataset, file, kind).await?;

    Ok(Json(json!({ "version_id": version.id, "part_size": PART_SIZE })))
}

async fn is_assistant(auth: &Auth<User>) -> laravel::Result<bool> {
    Ok(matches!(Visitor::of(auth).await?.through(), Through::Assistant(_)))
}

/// The parts that have arrived, so that an upload can continue where it stopped.
pub async fn index(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
) -> laravel::Result<Json<Vec<Value>>> {
    let version = DatasetVersion::fillable_or_404(&auth, id).await?;
    let parts = uploads::parts(&files, &version).await?;

    Ok(Json(
        parts
            .into_iter()
            .map(|(number, size)| json!({ "number": number, "size": size }))
            .collect(),
    ))
}

/// Stores one part, straight from the network to the storage.
pub async fn update(
    auth: Auth<User>,
    Params((id, number)): Params<(Uuid, i32)>,
    files: Inject<LargeFiles>,
    headers: HeaderMap,
    body: Body,
) -> laravel::Result<NoContent> {
    let mut version = DatasetVersion::fillable_or_404(&auth, id).await?;
    if !u64::try_from(number).is_ok_and(|number| (1..=uploads::part_count(&version)).contains(&number)) {
        return Err(laravel::abort(404));
    }
    let expected = uploads::part_size(&version, number.unsigned_abs().into());
    let (Status::Uploading, Some(upload_id)) = (version.status, version.upload_id.clone()) else {
        return Err(uploads::too_late(&files, &version).await?);
    };
    // The storage wants to know the size before the first byte. `LimitBody` has checked that it is not too large.
    let size = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse().ok())
        .ok_or_else(|| laravel::abort(411))?;
    // Only the announced size was checked against the limits.
    if size > expected {
        return Err(laravel::abort_with(
            413,
            lang::get!("This part is larger than the file has room for."),
        ));
    }

    // Someone else may have announced the file.
    if !version.needs_release && is_assistant(&auth).await? {
        update!(version { needs_release: true }).await?;
    }

    let stored = files
        .store_part(&version.original_key, &upload_id, number, size, body)
        .await?;

    if stored {
        Ok(NoContent)
    } else {
        Err(uploads::too_late(&files, &version).await?)
    }
}

pub async fn complete(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
) -> laravel::Result<NoContent> {
    let version = DatasetVersion::fillable_or_404(&auth, id).await?;
    uploads::complete(&files, Some(&Visitor::of(&auth).await?), &version).await?;

    Ok(NoContent)
}

pub async fn destroy(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
) -> laravel::Result<NoContent> {
    let version = DatasetVersion::fillable_or_404(&auth, id).await?;
    uploads::refuse_import(&version)?;
    if !uploads::give_up(&files, Some(&Visitor::of(&auth).await?), &version).await? {
        return Err(uploads::finished());
    }

    Ok(NoContent)
}
