//! What a collection of photos shows, and what its owner changes in it.

use std::collections::BTreeSet;

use laravel::db::{self, Condition};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::DateTime;
use serde_json::{Value, json};

use crate::models::{Dataset, Image, ImageState};
use crate::policies::Visitor;

/// The licences that a collection can have. Task 4 of the plan adds which of them allow sharing.
pub const LICENCES: [&str; 7] = [
    "All rights reserved",
    "CC0-1.0",
    "CC-BY-4.0",
    "CC-BY-SA-4.0",
    "CC-BY-NC-4.0",
    "CC-BY-2.0",
    "CC-BY-SA-2.0",
];

/// For a collection without one licence that holds for every photo. Its photos then have none.
pub const UNKNOWN_LICENCE: &str = "Unknown or not the same for all photos";

/// The most photos that a list on the page holds.
const LISTED: u64 = 60;

/// What the forms offer.
pub fn choices() -> Vec<&'static str> {
    LICENCES.into_iter().chain([UNKNOWN_LICENCE]).collect()
}

pub fn is_choice(licence: &str) -> bool {
    choices().contains(&licence)
}

/// For any other licence. It names them all, because a program does not see the list on the page.
pub fn refusal() -> String {
    format!("Choose a licence from the list: {}.", choices().join(", "))
}

/// The licence of each photo in a collection that has this one.
pub fn licence_of_photos(licence: &str) -> Option<&str> {
    LICENCES.contains(&licence).then_some(licence)
}

/// How many photos are on the map, lists of those that cannot be there, and how far covering faces has come.
pub async fn summary(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Value> {
    let usable = || shown(visitor, dataset) & Image::state.ne(ImageState::Failed);
    let covered = || shown(visitor, dataset) & Image::state.is_in([ImageState::Cleaned, ImageState::Checked]);

    // Before all else, because the page asks again only while photos wait. If the last one is covered during these reads,
    // it then asks once more, instead of keeping what was read before.
    let waiting = Image::query()
        .filter(shown(visitor, dataset) & Image::state.eq(ImageState::Waiting))
        .count()
        .await?;
    let changed_at: Option<Timestamp> = Image::query()
        .filter(shown(visitor, dataset))
        .max(Image::updated_at)
        .await?;

    Ok(json!({
        // Tells the page when to ask for the map again.
        "changed_at": changed_at,
        "placed": Image::query().filter(usable() & is_placed()).count().await?,
        "unplaced": list(usable() & !is_placed()).await?,
        "failed": list(shown(visitor, dataset) & Image::state.eq(ImageState::Failed)).await?,
        "waiting": waiting,
        "covered": Image::query().filter(covered()).count().await?,
        "unsure": unsure(covered()).await?,
    }))
}

/// The covered photos that a person should look at first, with the most doubtful ones on top.
async fn unsure(covered: Condition) -> laravel::Result<Value> {
    let is_unsure: Condition = db::raw!(
        "EXISTS (SELECT 1 FROM image_runs WHERE image_runs.id = images.current_run_id
                                            AND jsonb_array_length(image_runs.unsure) > 0)"
    )
    .into();
    let photos = covered & is_unsure;
    let count = Image::query().filter(photos.clone()).count().await?;
    let first: Vec<Unsure> = db::table("images")
        .filter(photos)
        .join("image_runs", db::raw!("image_runs.id = images.current_run_id"))
        .select(["images.id", "images.name", "images.current_run_id", "image_runs.unsure"])
        .order_by(db::raw!("jsonb_array_length(image_runs.unsure)").desc())
        .order_by("images.name")
        .order_by("images.id")
        .limit(LISTED)
        .get()
        .await?;
    let first: Vec<_> = first
        .into_iter()
        .map(|photo| {
            let places = photo.unsure.as_array().into_iter().flatten();
            let reasons: BTreeSet<_> = places.filter_map(|place| place["reason"].as_str()).collect();
            json!({ "id": photo.id, "name": photo.name, "run": photo.current_run_id, "reasons": reasons })
        })
        .collect();

    Ok(json!({ "count": count, "photos": first }))
}

#[derive(db::FromRow)]
struct Unsure {
    id: Uuid,
    name: String,
    current_run_id: Option<Uuid>,
    unsure: Value,
}

fn shown(visitor: &Visitor, dataset: &Dataset) -> Condition {
    Image::dataset_id.eq(dataset.id) & Image::visible_to(visitor)
}

/// The model does not know the column.
fn is_placed() -> Condition {
    db::raw!("images.position IS NOT NULL").into()
}

/// The first photos by name, and how many there are.
async fn list(photos: Condition) -> laravel::Result<Value> {
    let count = Image::query().filter(photos.clone()).count().await?;
    let first = Image::query()
        .filter(photos)
        .order_by(Image::name.asc())
        .order_by(Image::id.asc())
        .limit(LISTED)
        .get()
        .await?;
    let first: Vec<_> = first
        .iter()
        .map(|image| {
            json!({
                "id": image.id,
                "name": image.name,
                "run": image.current_run_id,
                "taken_at": image.taken_at,
                "reason": image.failure_reason,
            })
        })
        .collect();

    Ok(json!({ "count": count, "photos": first }))
}

#[derive(db::FromRow)]
struct Placed {
    id: Uuid,
    name: String,
    taken_at: Option<DateTime>,
    direction: Option<f64>,
    licence: Option<String>,
    state: ImageState,
    current_run_id: Option<Uuid>,
    longitude: f64,
    latitude: f64,
}

/// The photos that have a place, as GeoJSON.
pub async fn on_the_map(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Value> {
    let condition = shown(visitor, dataset) & is_placed();
    let photos: Vec<Placed> = db::table("images")
        .filter(condition & Image::state.ne(ImageState::Failed))
        .select([
            "images.id",
            "images.name",
            "images.taken_at",
            "images.direction",
            "images.licence",
            "images.state",
            "images.current_run_id",
        ])
        .add_select([
            db::raw!("ST_X(images.position)").alias("longitude"),
            db::raw!("ST_Y(images.position)").alias("latitude"),
        ])
        .order_by("images.id")
        .get()
        .await?;
    let features: Vec<_> = photos
        .into_iter()
        .map(|photo| {
            json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [photo.longitude, photo.latitude] },
                "properties": {
                    "id": photo.id,
                    "name": photo.name,
                    "taken_at": photo.taken_at,
                    "direction": photo.direction,
                    "licence": photo.licence,
                    "state": photo.state,
                    "run": photo.current_run_id,
                },
            })
        })
        .collect();

    Ok(json!({ "type": "FeatureCollection", "features": features }))
}

/// Puts a photo on the map, if the collection still belongs to the visitor.
pub async fn place(visitor: &Visitor, image: &Image, longitude: f64, latitude: f64) -> laravel::Result<()> {
    let (id, now): (Uuid, Timestamp) = (image.id, laravel::now().into());
    db::transaction(async |_| {
        Dataset::locked_or_404(image.dataset_id, Dataset::managed_by(visitor)).await?;
        db::query!(
            "UPDATE images SET position = ST_SetSRID(ST_MakePoint({longitude}, {latitude}), 4326), updated_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;

        Ok(())
    })
    .await
}

/// Gives the photos the new licence of their collection, except those that have one of their own.
pub async fn change_licence(dataset_id: Uuid, old: &str, new: &str) -> laravel::Result<()> {
    let (old, new) = (licence_of_photos(old), licence_of_photos(new));
    let now: Timestamp = laravel::now().into();
    db::query!(
        "UPDATE images SET licence = {new}, updated_at = {now}
         WHERE dataset_id = {dataset_id} AND licence IS NOT DISTINCT FROM {old}"
    )
    .update()
    .await?;

    Ok(())
}
