//! The small picture that stands for a dataset in a list.
mod support;

use app::models::{AccessLog, DatasetVersion, Grant, Status, VersionStyle};
use app::services::pictures::{GROUND_COLOURS, LAYER_COLOURS};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::photos::{archive_of, check, photo};
use support::raster::{elevation, raster_version};
use support::vector::{VIENNA, cities, vector_version};
use support::{assert_hidden, dataset_of, grant, people, store_derived, user, version_of};

fn url(version: &DatasetVersion) -> String {
    format!("/versions/{}/picture", version.id)
}

/// The colour at a place of a picture of `bounds`, which has this share of room on each side.
fn colour_at(png: &[u8], [west, south, east, north]: [f64; 4], room: f64, (longitude, latitude): (f64, f64)) -> String {
    let picture = image::load_from_memory(png).expect("a picture").to_rgb8();
    assert_eq!(picture.dimensions(), (256, 256));
    let down = |latitude: f64| (1.0 - latitude.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0;
    let across = |longitude: f64| (longitude + 180.0) / 360.0;
    let (left, right, top, bottom) = (across(west), across(east), down(north), down(south));
    let span = (right - left).max(bottom - top) * (1.0 + 2.0 * room);
    let pixel = |place: f64, middle: f64| (((place - middle) / span + 0.5) * 256.0) as u32;
    let [red, green, blue] = picture
        .get_pixel(
            pixel(across(longitude), (left + right) / 2.0),
            pixel(down(latitude), (top + bottom) / 2.0),
        )
        .0;

    format!("#{red:02x}{green:02x}{blue:02x}")
}

const EUROPE: [f64; 4] = [-25.0, 34.0, 45.0, 72.0];

async fn styled(version: &DatasetVersion, style: Value) -> laravel::Result<()> {
    create!(VersionStyle {
        version_id: version.id,
        style: style
    })
    .await?;

    Ok(())
}

#[laravel::test]
async fn a_raster_is_drawn_in_its_saved_style_and_asked_for_again_each_time(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&owner).await?, &file).await?;

    let plain = app.get(url(&version)).acting_as(&owner).await;
    plain
        .assert_ok()
        .assert_header("content-type", "image/png")
        .assert_header("cache-control", "private, no-cache");
    let etag = plain.header("etag").expect("an etag").to_owned();
    let again = app
        .get(url(&version))
        .header("if-none-match", &etag)
        .acting_as(&owner)
        .await;
    assert_eq!(again.status(), 304);
    assert!(again.bytes().is_empty());

    // Everything is above this range, so all of it has the highest colour of the ramp.
    styled(
        &version,
        json!({ "type": "ramp", "min": 1.0, "max": 2.0, "ramp": "grey" }),
    )
    .await?;
    let changed = app
        .get(url(&version))
        .header("if-none-match", &etag)
        .acting_as(&owner)
        .await;
    changed.assert_ok();
    let bounds = [15.29, 48.22, 15.99, 48.69];
    assert_eq!(colour_at(changed.bytes(), bounds, 0.0, (15.6, 48.4)), "#ffffff");
    assert_ne!(colour_at(plain.bytes(), bounds, 0.0, (15.6, 48.4)), "#ffffff");

    Ok(())
}

#[laravel::test]
async fn a_vector_file_is_drawn_as_on_the_map(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = cities();
    let mut version = vector_version(&app, &dataset_of(&owner).await?, &file).await?;
    let mut facts = version.meta.clone().expect("facts");
    facts["layers"][0]["fields"] = json!([{ "name": "name", "type": "string" }]);
    update!(version { meta: facts }).await?;

    let plain = app.get(url(&version)).acting_as(&owner).await;
    plain.assert_ok().assert_header("content-type", "image/png");
    assert_eq!(colour_at(plain.bytes(), EUROPE, 0.08, VIENNA), LAYER_COLOURS[0]);
    assert_eq!(colour_at(plain.bytes(), EUROPE, 0.08, (-15.0, 45.0)), GROUND_COLOURS[0]);
    assert_eq!(colour_at(plain.bytes(), EUROPE, 0.08, (42.0, 52.0)), GROUND_COLOURS[1]);

    let layer = json!({
        "layer": "places", "colour": "#010203", "mode": "categories", "by": "name",
        "stops": [{ "value": "Madrid", "colour": "#aa0011", "label": null }], "label": null, "popup": [],
    });
    styled(&version, json!({ "type": "vector", "layers": [layer] })).await?;
    let styled = app.get(url(&version)).acting_as(&owner).await;
    // Far from any other city, which could cover it.
    let madrid = (-3.6853, 40.4020);
    assert_eq!(colour_at(styled.bytes(), EUROPE, 0.08, madrid), "#aa0011");
    assert_eq!(colour_at(styled.bytes(), EUROPE, 0.08, VIENNA), "#010203");

    Ok(())
}

#[laravel::test]
async fn a_list_of_pictures_opens_nothing(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &people.dataset, &file).await?;

    app.get(url(&version)).acting_as(&people.colleague).await.assert_ok();

    assert_eq!(AccessLog::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn only_those_who_see_the_dataset_get_its_picture(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let mut version = raster_version(&app, &people.dataset, &file).await?;

    // Asked for first, so that it is drawn when the others ask.
    let response = app.get(url(&version)).acting_as(&people.colleague).await;
    let etag = response.assert_ok().header("etag").unwrap().to_owned();
    let addresses = |id: &str| vec![format!("/versions/{id}/picture")];
    assert_hidden(&app, &people, &version.id.to_string(), &etag, addresses).await;

    // Whoever loses access gets nothing more, also with the tag.
    Grant::query()
        .filter(Grant::user_id.eq(people.colleague.id))
        .delete()
        .await?;
    let gone = app
        .get(url(&version))
        .header("if-none-match", &etag)
        .acting_as(&people.colleague)
        .await;
    assert_eq!(gone.status(), 404);

    update!(version {
        withdrawn_at: laravel::now()
    })
    .await?;
    let editor = app.get(url(&version)).acting_as(&people.editor).await;
    editor.assert_ok();
    let grouped = app.get(url(&version)).acting_as(&people.grouped).await;
    assert_eq!(grouped.status(), 410);

    Ok(())
}

#[laravel::test]
async fn whoever_may_only_find_a_dataset_gets_no_picture(app: Application) -> laravel::Result<()> {
    let mut dataset = dataset_of(&user().await?).await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset, &file).await?;
    update!(dataset { on_request: true }).await?;

    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&user().await?)
        .await
        .assert_ok();
    let picture = app.get(url(&version)).acting_as(&user().await?).await;
    assert_eq!(picture.status(), 404);

    Ok(())
}

#[laravel::test]
async fn a_collection_shows_its_first_photo_that_nothing_hides(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (colleague, stranger) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &colleague, None).await?;
    let archive = archive_of(&dataset).await?;
    // The first one is not checked yet.
    photo(&archive, "a.jpg", None).await?;
    let first = photo(&archive, "b.jpg", None).await?;
    let second = photo(&archive, "c.jpg", None).await?;
    let etag = async |person| {
        let response = app.get(url(&archive)).acting_as(person).await;
        (response.status().as_u16(), response.header("etag").map(str::to_owned))
    };
    assert_eq!(etag(&owner).await, (404, None));

    check(&first).await?;
    check(&second).await?;
    let shown = |photo: &app::models::Image| {
        let run = photo.current_run_id.expect("a run");
        (200, Some(format!("\"{run}-small.jpg\"")))
    };
    assert_eq!(etag(&colleague).await, shown(&first));
    assert_eq!(etag(&stranger).await, (404, None));

    let mut withheld = app::models::Image::find_or_fail(first.id).await?;
    update!(withheld {
        withheld_at: laravel::now()
    })
    .await?;
    assert_eq!(etag(&colleague).await, shown(&second));
    assert_eq!(etag(&owner).await, shown(&second));
    assert_eq!(AccessLog::query().count().await?, 0);

    // Another archive of the same collection stands for it only while others get that one.
    let mut later = archive_of(&dataset).await?;
    assert_eq!(app.get(url(&later)).acting_as(&colleague).await.status(), 200);
    update!(later {
        withdrawn_at: laravel::now()
    })
    .await?;
    assert_eq!(app.get(url(&later)).acting_as(&colleague).await.status(), 404);

    Ok(())
}

#[laravel::test]
async fn a_version_that_is_not_ready_has_no_picture(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut version = version_of(&dataset_of(&owner).await?).await?;
    update!(version {
        status: Status::Converting
    })
    .await?;

    assert_eq!(app.get(url(&version)).acting_as(&owner).await.status(), 409);

    // A file that is missing or damaged is an error, and is not kept: the next one to ask gets the picture.
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&owner).await?, &file).await?;
    let damaged = tempfile::NamedTempFile::new()?;
    store_derived(&app, &version, damaged.path()).await?;
    assert_eq!(app.get(url(&version)).acting_as(&owner).await.status(), 500);
    store_derived(&app, &version, &file).await?;
    app.get(url(&version)).acting_as(&owner).await.assert_ok();

    Ok(())
}

#[test]
fn the_colours_are_those_of_the_page() {
    let layers = include_str!("../resources/js/lib/layer-colour.ts");
    let list = LAYER_COLOURS.map(|colour| format!("'{colour}'")).join(", ");
    assert!(layers.contains(&format!("[{list}]")), "{list}");

    let basemaps = include_str!("../resources/js/lib/basemaps.ts");
    for colour in GROUND_COLOURS {
        assert!(basemaps.contains(colour), "{colour}");
    }
}
