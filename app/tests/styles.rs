//! Saved styles: who sees them, what is refused, and what a later file takes over.

mod support;

use std::path::PathBuf;

use app::models::{Dataset, DatasetVersion, Kind, Status, User, VersionStyle};
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::raster::{LATITUDE, LONGITUDE, ZOOM, elevation, raster_version};
use support::{people, run, store_derived, tile_at, version_of};

/// A ready vector version with a layer `places` that has these columns. Its tiles are not asked for.
async fn places(dataset: &Dataset, number: i32, columns: &[(&str, &str)]) -> laravel::Result<DatasetVersion> {
    let fields: Vec<_> = columns
        .iter()
        .map(|(name, kind)| json!({ "name": name, "type": kind }))
        .collect();
    let facts = json!({
        "layers": [{
            "name": "places", "geometry": "point", "fields": fields,
            "source": {"crs": "EPSG:3035", "rows": 48, "columns": []},
        }],
        "minzoom": 0, "maxzoom": 8, "bounds": [-25.0, 34.0, 45.0, 72.0],
    });

    create!(DatasetVersion {
        dataset_id: dataset.id,
        number: number,
        kind: Kind::Vector,
        status: Status::Ready,
        meta: facts,
        original_key: "originals/test",
        original_name: "places.gpkg",
        size_bytes: 1,
        released_at: laravel::now(),
    })
    .await
}

const COLUMNS: [(&str, &str); 3] = [("name", "string"), ("people", "number"), ("capital", "boolean")];

/// A style that colours by `name`, labels by it and shows two columns on a tap.
fn named() -> Value {
    json!({ "type": "vector", "layers": [{
        "layer": "places", "colour": "#112233", "mode": "categories", "by": "name",
        "stops": [{ "value": "Wien", "colour": "#FF0000", "label": "Capital" }],
        "label": "name", "popup": ["name", "people"],
    }]})
}

async fn save(app: &Application, person: &User, version: &DatasetVersion, style: Value) -> TestResponse {
    app.put(format!("/versions/{}/style", version.id))
        .json(style)
        .acting_as(person)
        .await
}

/// The style of the map on the dataset page, as this person gets it.
async fn shown(app: &Application, person: &User, dataset: &Dataset) -> Value {
    props(app, person, format!("/datasets/{}", dataset.id)).await["file"]["map"]["style"].clone()
}

async fn props(app: &Application, person: &User, url: String) -> Value {
    let response = app
        .get(url)
        .header("x-inertia", "true")
        .header("x-requested-with", "XMLHttpRequest")
        .acting_as(person)
        .await;
    response.assert_ok();

    serde_json::from_str::<Value>(&response.text()).unwrap()["props"].clone()
}

#[laravel::test]
async fn a_saved_style_is_what_the_next_visitor_sees_first(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = places(&people.dataset, 1, &COLUMNS).await?;

    assert_eq!(shown(&app, &people.colleague, &people.dataset).await, Value::Null);
    save(&app, &people.owner, &version, named())
        .await
        .assert_redirect_to(format!("/versions/{}/style", version.id));

    let saved = VersionStyle::query().first_or_fail().await?;
    assert_eq!(saved.updated_by, Some(people.owner.id));

    let style = shown(&app, &people.colleague, &people.dataset).await;
    assert_eq!(style["layers"][0]["by"], "name");
    assert_eq!(style["layers"][0]["stops"][0]["colour"], "#ff0000");
    assert_eq!(style["layers"][0]["popup"], json!(["name", "people"]));

    Ok(())
}

#[laravel::test]
async fn only_the_owner_saves_and_removes_a_style(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = places(&people.dataset, 1, &COLUMNS).await?;
    let url = format!("/versions/{}/style", version.id);

    for person in [&people.colleague] {
        app.get(url.clone()).acting_as(person).await.assert_not_found();
        save(&app, person, &version, named()).await.assert_not_found();
        app.delete(url.clone()).acting_as(person).await.assert_not_found();
    }
    for (who, person) in &people.refused {
        let response = match person {
            Some(person) => save(&app, person, &version, json!({ "type": "nonsense" })).await,
            None => app.put(url.clone()).json(named()).await,
        };
        assert_eq!(response.status(), 404, "{who}");
    }
    assert_eq!(VersionStyle::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_style_that_cannot_be_drawn_is_refused(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = places(&people.dataset, 1, &COLUMNS).await?;
    let layer = |change: Value| {
        let mut layer = named()["layers"][0].clone();
        layer
            .as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        json!({ "type": "vector", "layers": [layer] })
    };
    let stop = |value: &str, colour: &str| json!({ "value": value, "colour": colour });
    let many: Vec<_> = (0..65).map(|n| stop(&n.to_string(), "#000000")).collect();
    let wrong = [
        json!({ "type": "nonsense" }),
        json!({ "type": "ramp", "min": 0, "max": 1 }),
        layer(json!({ "layer": "rivers" })),
        layer(json!({ "colour": "red" })),
        layer(json!({ "colour": "#fff" })),
        layer(json!({ "by": "height" })),
        layer(json!({ "label": "height" })),
        layer(json!({ "popup": ["height"] })),
        layer(json!({ "stops": [] })),
        layer(json!({ "stops": many })),
        layer(json!({ "stops": [stop("a", "#000000"), stop("a", "#111111")] })),
        layer(json!({ "stops": [stop("a", "#00000g")] })),
        layer(json!({ "mode": "steps" })),
        layer(json!({ "mode": "steps", "by": "people", "stops": [stop("many", "#000000")] })),
        layer(json!({ "mode": "steps", "by": "people", "stops": [stop("NaN", "#000000")] })),
        layer(json!({ "by": "capital", "stops": [stop("yes", "#000000")] })),
    ];

    for style in wrong {
        app.travel(1.minutes());
        let response = save(&app, &people.owner, &version, style.clone()).await;
        assert_eq!(response.status(), 422, "{style}");
    }
    assert_eq!(VersionStyle::query().count().await?, 0);

    // Steps are kept in rising order, as numbers.
    let steps = layer(json!({
        "mode": "steps", "by": "people", "stops": [stop("1000", "#000000"), stop("20", "#111111")],
    }));
    save(&app, &people.owner, &version, steps).await;
    let style = shown(&app, &people.owner, &people.dataset).await;
    assert_eq!(style["layers"][0]["stops"][0]["value"], json!(20.0));
    assert_eq!(style["layers"][0]["stops"][1]["value"], json!(1000.0));

    Ok(())
}

#[laravel::test]
async fn a_refusal_names_the_field_and_not_its_place_in_the_request(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = places(&people.dataset, 1, &COLUMNS).await?;
    let mut style = named();
    style["layers"][0]["stops"][0]["colour"] = json!("red");

    let response = save(&app, &people.owner, &version, style).await;

    let said = response.json()["errors"]["layers.0.stops.0.colour"][0].clone();
    assert_eq!(said, "The colour field format is invalid.");

    Ok(())
}

#[laravel::test]
async fn a_later_file_keeps_the_look_as_far_as_it_has_the_columns(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let first = places(&people.dataset, 1, &COLUMNS).await?;
    save(&app, &people.owner, &first, named()).await;
    let second = places(&people.dataset, 2, &[("name", "string")]).await?;

    let style = shown(&app, &people.colleague, &people.dataset).await;
    assert_eq!(style["layers"][0]["by"], "name");
    assert_eq!(style["layers"][0]["popup"], json!(["name"]));
    let editor = props(&app, &people.owner, format!("/versions/{}/style", second.id)).await;
    assert_eq!(editor["own_style"], false);
    assert!(editor["dropped"][0].as_str().unwrap().contains("people"), "{editor}");

    // Its own style counts from now on, and removing it brings the earlier one back.
    save(&app, &people.owner, &second, json!({ "type": "vector", "layers": [] })).await;
    assert_eq!(shown(&app, &people.owner, &people.dataset).await["layers"], json!([]));
    app.delete(format!("/versions/{}/style", second.id))
        .acting_as(&people.owner)
        .await
        .assert_redirect_to(format!("/versions/{}/style", second.id));
    assert_eq!(
        shown(&app, &people.owner, &people.dataset).await["layers"][0]["by"],
        "name"
    );

    // And removing the first leaves the default.
    app.delete(format!("/versions/{}/style", first.id))
        .acting_as(&people.owner)
        .await;
    assert_eq!(shown(&app, &people.owner, &people.dataset).await, Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_style_of_a_version_that_is_not_shown_reaches_nobody(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    places(&people.dataset, 1, &COLUMNS).await?;
    let mut unshown = places(&people.dataset, 2, &COLUMNS).await?;
    save(&app, &people.owner, &unshown, named()).await;
    update!(unshown { status: Status::Failed }).await?;
    places(&people.dataset, 3, &COLUMNS).await?;

    assert_eq!(shown(&app, &people.colleague, &people.dataset).await, Value::Null);
    save(&app, &people.owner, &unshown, named()).await.assert_status(409);

    Ok(())
}

/// A file with red, green and blue bands, ready for the map.
fn colour_image() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("raster.tif");
    #[rustfmt::skip]
    run("gdal_translate", &[
        "-q", "-of", "COG", "-co", "TILING_SCHEME=GoogleMapsCompatible", "-co", "COMPRESS=ZSTD",
        "../tests/data/satellite-rgb-uint8.tif", target.to_str().unwrap(),
    ]);
    (dir, target)
}

#[laravel::test]
async fn a_colour_image_has_no_colours_to_edit(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = colour_image();
    let mut version = version_of(&people.dataset).await?;
    let facts = json!({
        "bands": 3, "dtype": "uint8", "nodata": null, "alpha": false, "min": 0, "max": 255,
        "minzoom": 0, "maxzoom": 12, "bounds": [0.0, 0.0, 1.0, 1.0],
        "source": {"crs": "EPSG:4326", "bands": 3, "width": 10, "height": 10, "pixel_size": [0.1, 0.1]},
    });
    update!(version { meta: facts }).await?;
    store_derived(&app, &version, &file).await?;

    let editor = props(&app, &people.owner, format!("/versions/{}/style", version.id)).await;
    assert_eq!(editor["map"]["range"], Value::Null);
    assert_eq!(editor["map"]["classes"], false);
    for style in [
        json!({ "type": "ramp", "min": 0, "max": 1 }),
        json!({ "type": "classes", "classes": [{ "value": 1, "colour": "#000000" }] }),
    ] {
        save(&app, &people.owner, &version, style).await.assert_status(422);
    }

    Ok(())
}

#[laravel::test]
async fn a_raster_takes_a_range_or_classes(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &people.dataset, &file).await?;
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    let tile = format!("/versions/{}/raster/{ZOOM}/{x}/{y}", version.id);
    let many: Vec<_> = (0..65).map(|n| json!({ "value": n, "colour": "#000000" })).collect();

    for wrong in [
        json!({ "type": "ramp", "min": 2, "max": 2 }),
        json!({ "type": "ramp", "min": "NaN", "max": 2 }),
        json!({ "type": "ramp", "max": 2 }),
        json!({ "type": "classes", "classes": [] }),
        json!({ "type": "classes", "classes": many }),
        json!({ "type": "classes", "classes": [
            { "value": 1, "colour": "#000000" }, { "value": 1.0, "colour": "#111111" },
        ]}),
        json!({ "type": "vector", "layers": [] }),
    ] {
        app.travel(1.minutes());
        save(&app, &people.owner, &version, wrong).await.assert_status(422);
    }

    let classes = json!({ "type": "classes", "classes": [{ "value": 200, "colour": "#1F77B4", "label": "Low" }] });
    save(&app, &people.owner, &version, classes).await;
    let style = shown(&app, &people.colleague, &people.dataset).await;
    assert_eq!(style["classes"][0]["colour"], "#1f77b4");

    // A range may leave one value out, such as that of a background.
    let hidden = json!({ "type": "ramp", "min": 0, "max": 9, "ramp": "grey", "hidden": -128 });
    app.travel(1.minutes());
    save(&app, &people.owner, &version, hidden).await;
    assert_eq!(shown(&app, &people.colleague, &people.dataset).await["hidden"], -128.0);
    let text = json!({ "type": "ramp", "min": 0, "max": 9, "hidden": "sea" });
    save(&app, &people.owner, &version, text).await.assert_status(422);
    let plain = app.get(&tile).acting_as(&people.owner).await;
    let without = app.get(format!("{tile}?hidden=-128")).acting_as(&people.owner).await;
    without.assert_ok();
    assert_ne!(plain.header("etag"), without.header("etag"));
    let style = shown(&app, &people.colleague, &people.dataset).await;

    // Looking with other colours saves nothing.
    app.get(format!("{tile}?min=1&max=2&ramp=grey"))
        .acting_as(&people.owner)
        .await
        .assert_ok();
    assert_eq!(shown(&app, &people.colleague, &people.dataset).await, style);

    Ok(())
}

#[laravel::test]
async fn classes_in_a_tile_address_are_checked_after_access(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &people.dataset, &file).await?;
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    let tile = |classes: &str| format!("/versions/{}/raster/{ZOOM}/{x}/{y}?classes={classes}", version.id);
    let many = (0..65).map(|n| format!("{n}:000000")).collect::<Vec<_>>().join(",");

    for wrong in ["1", "1:fff", "1:+fffff", "x:000000", "NaN:000000", "1:000000,", &many] {
        app.travel(1.minutes());
        app.get(tile(wrong))
            .acting_as(&people.colleague)
            .await
            .assert_status(422);
        for (_, person) in &people.refused {
            let request = app.get(tile(wrong));
            let response = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            assert_eq!(response.status(), 404);
        }
    }

    let mut tags = Vec::new();
    for classes in ["200:1f77b4", "200:ff7f0e", "201:1f77b4"] {
        let response = app.get(tile(classes)).acting_as(&people.colleague).await;
        response.assert_ok();
        tags.push(response.headers()["etag"].clone());
    }
    tags.dedup();
    assert_eq!(tags.len(), 3);

    Ok(())
}

#[laravel::test]
async fn names_and_values_keep_the_spaces_that_the_file_has(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = places(&people.dataset, 1, &[("name ", "string")]).await?;
    let style = json!({ "type": "vector", "layers": [{
        "layer": "places", "mode": "categories", "by": "name ",
        "stops": [{ "value": "Wien ", "colour": "#000000" }],
        "label": "name ", "popup": ["name "],
    }]});

    save(&app, &people.owner, &version, style).await;

    let layer = shown(&app, &people.owner, &people.dataset).await["layers"][0].clone();
    assert_eq!(layer["by"], "name ");
    assert_eq!(layer["stops"][0]["value"], "Wien ");
    assert_eq!(layer["label"], "name ");
    assert_eq!(layer["popup"], json!(["name "]));

    Ok(())
}

#[laravel::test]
async fn a_number_still_matches_when_a_later_file_holds_it_as_text(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let first = places(&people.dataset, 1, &[("code", "number")]).await?;
    let style = json!({ "type": "vector", "layers": [{
        "layer": "places", "mode": "categories", "by": "code",
        "stops": [{ "value": "20", "colour": "#000000" }],
    }]});
    save(&app, &people.owner, &first, style).await;
    places(&people.dataset, 2, &[("code", "string")]).await?;

    let shown = shown(&app, &people.owner, &people.dataset).await;
    assert_eq!(shown["layers"][0]["stops"][0]["value"], "20");

    Ok(())
}

#[laravel::test]
async fn a_later_file_takes_nothing_from_a_withdrawn_version(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut first = places(&people.dataset, 1, &COLUMNS).await?;
    save(&app, &people.owner, &first, named()).await;
    update!(first {
        withdrawn_at: laravel::now()
    })
    .await?;
    places(&people.dataset, 2, &COLUMNS).await?;

    assert_eq!(shown(&app, &people.colleague, &people.dataset).await, Value::Null);

    Ok(())
}

#[laravel::test]
async fn the_classes_of_a_file_are_shown_until_a_style_is_saved(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let mut version = raster_version(&app, &people.dataset, &file).await?;
    let mut facts = version.meta.clone().expect("facts");
    facts["classes"] = json!([
        { "value": 200, "colour": "#1f77b4", "label": "Low" },
        { "value": 300, "colour": "#d95f02", "label": null },
    ]);
    update!(version { meta: facts.clone() }).await?;

    let style = shown(&app, &people.colleague, &people.dataset).await;
    assert_eq!(style["type"], "classes");
    assert_eq!(style["classes"][0]["label"], "Low");
    assert_eq!(style["classes"][0]["colour"], "#1f77b4");

    let ramp = json!({ "type": "ramp", "min": 0, "max": 9, "ramp": "grey" });
    save(&app, &people.owner, &version, ramp).await;
    assert_eq!(shown(&app, &people.colleague, &people.dataset).await["type"], "ramp");

    // What a style could not be saved with is not shown either.
    app.delete(format!("/versions/{}/style", version.id))
        .acting_as(&people.owner)
        .await;
    facts["classes"][1]["colour"] = json!("red");
    update!(version { meta: facts }).await?;
    assert_eq!(shown(&app, &people.colleague, &people.dataset).await, Value::Null);

    Ok(())
}
