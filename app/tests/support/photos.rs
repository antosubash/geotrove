//! Photos of a collection, as the import leaves them.

use app::models::{Dataset, DatasetKind, DatasetVersion, Image, ImageSize, ImageState, Kind, Status};
use laravel::model::update;
use laravel::str::Uuid;
use laravel::{db, storage};
use serde_json::Value;

use super::version_of;

pub const PLACE: (f64, f64) = (16.37, 48.21);

/// Turns the dataset into a collection with a ready archive.
pub async fn archive_of(dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let mut dataset = Dataset::find_or_fail(dataset.id).await?;
    update!(dataset {
        kind: DatasetKind::Images,
        licence: "CC-BY-4.0"
    })
    .await?;
    let mut version = version_of(&dataset).await?;
    update!(version {
        kind: Kind::Images,
        status: Status::Ready
    })
    .await?;

    Ok(version)
}

/// A photo with files that hold their own names.
pub async fn photo(version: &DatasetVersion, name: &str, place: Option<(f64, f64)>) -> laravel::Result<Image> {
    let (id, run_id) = (laravel::str::uuid7(), laravel::str::uuid7());
    let key = Image::original_key_of(version.id, id);
    let disk = storage::disk("s3")?;
    disk.put(&key, "original").await?;
    for size in ImageSize::ALL {
        disk.put(&Image::copy_key(version.id, id, run_id, size), size.file_name())
            .await?;
    }

    let (dataset_id, version_id): (Uuid, Uuid) = (version.dataset_id, version.id);
    let (longitude, latitude) = (place.map(|place| place.0), place.map(|place| place.1));
    db::query!(
        "INSERT INTO images (id, dataset_id, version_id, name, checksum, original_key, current_run_id, position,
                             taken_at, licence, state, created_at, updated_at)
         VALUES ({id}, {dataset_id}, {version_id}, {name}, {name}, {key}, {run_id},
                 ST_SetSRID(ST_MakePoint({longitude}, {latitude}), 4326), '2024-05-31T14:03:09', 'CC-BY-4.0',
                 'waiting', now(), now())"
    )
    .insert()
    .await?;

    db::query!(
        "INSERT INTO image_runs (id, image_id, models, areas, unsure, created_at)
         VALUES ({run_id}, {id}, '[]', '[]', '[]', now())"
    )
    .insert()
    .await?;

    Image::find_or_fail(id).await
}

/// Opens a covered photo to those who see its collection.
pub async fn check(image: &Image) -> laravel::Result<()> {
    let mut image = image.clone();

    update!(image {
        state: ImageState::Checked
    })
    .await
}

/// A photo whose faces and number plates a program has covered, with what it was unsure about.
pub async fn covered_photo(version: &DatasetVersion, name: &str, unsure: &Value) -> laravel::Result<Image> {
    cover(photo(version, name, None).await?, unsure).await
}

/// Makes a photo look as if a program had covered it.
pub async fn cover(mut image: Image, unsure: &Value) -> laravel::Result<Image> {
    let run_id = image.current_run_id;
    db::query!(
        "UPDATE image_runs SET unsure = {unsure}, models = '[{{\"name\": \"a model\", \"version\": \"1\"}}]'
         WHERE id = {run_id}"
    )
    .update()
    .await?;
    update!(image {
        state: ImageState::Cleaned
    })
    .await?;

    Ok(image)
}
