//! A newer version of a dataset on a map: the editor offers it and says what it leaves out, and only the author takes it.
mod support;

use app::models::PresentationKind;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::presentations::{draft_by, save, vector_of};
use support::{dataset_of, user};

async fn newer(app: &Application, made: &app::models::Presentation, author: &app::models::User) -> Value {
    let page = app
        .get(format!("/presentations/{}/edit", made.id))
        .acting_as(author)
        .await
        .assert_ok()
        .assert_inertia();

    page.prop("newer").expect("the newer versions").clone()
}

#[laravel::test]
async fn a_newer_version_is_offered_with_what_it_leaves_out(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let old = vector_of(&dataset).await?;
    let style = json!({ "type": "vector", "layers": [
        { "layer": "places", "mode": "single", "colour": "#ff0000", "stops": [], "popup": ["country", "people "] },
    ] });
    let content = json!({ "title": "Rain", "layers": [
        { "id": "a", "version_id": old.id, "style": style, "off": ["places"] },
    ] });
    let made = draft_by(&author, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    save(&app, &made, &author, 0, &content).await.assert_ok();
    assert_eq!(newer(&app, &made, &author).await, json!({}));

    let mut new = vector_of(&dataset).await?;
    let facts = json!({
        "layers": [{
            "name": "places", "geometry": "point",
            "fields": [{ "name": "country", "type": "string" }],
            "source": { "crs": "EPSG:4326", "rows": 48, "columns": [] },
        }],
        "tables": 1, "minzoom": 0, "maxzoom": 8, "bounds": [-25.0, 34.0, 45.0, 72.0],
    });
    laravel::model::update!(new { meta: facts }).await?;

    let offered = newer(&app, &made, &author).await;
    let layer = offered
        .as_object()
        .and_then(|all| all.values().next())
        .expect("one offer");
    assert_eq!(layer["from"], json!(old.id));
    assert_eq!(layer["source"]["version_id"], json!(new.id));
    assert_eq!(layer["source"]["number"], 2);
    assert_eq!(layer["left_out"], json!(["Layer “places” has no column “people ”."]));
    assert_eq!(layer["take"]["style"]["layers"][0]["popup"], json!(["country"]));
    assert_eq!(layer["take"]["off"], json!(["places"]));

    // What the offer says can be saved as it is.
    let taken = json!({ "title": "Rain", "layers": [{
        "id": offered.as_object().and_then(|all| all.keys().next()).expect("its layer"),
        "version_id": new.id,
        "style": layer["take"]["style"],
        "off": layer["take"]["off"],
    }] });
    save(&app, &made, &author, 1, &taken).await.assert_ok();
    assert_eq!(newer(&app, &made, &author).await, json!({}));

    Ok(())
}

#[laravel::test]
async fn a_dataset_that_the_author_may_no_longer_open_offers_nothing(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let dataset = dataset_of(&user().await?).await?;
    let old = vector_of(&dataset).await?;
    vector_of(&dataset).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": old.id }] });
    let made = draft_by(&author, PresentationKind::Map, &content).await?;

    assert_eq!(newer(&app, &made, &author).await, json!({}));

    Ok(())
}

#[laravel::test]
async fn the_editor_says_that_a_table_has_no_map(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let old = vector_of(&dataset).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": old.id }] });
    let made = draft_by(&author, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    save(&app, &made, &author, 0, &content).await.assert_ok();

    // The corrected file has no places, such as a spreadsheet.
    let mut new = support::version_of(&dataset).await?;
    let facts = json!({ "layers": [{ "name": "rain", "source": { "rows": 2, "columns": [] } }], "tables": 1 });
    laravel::model::update!(new {
        kind: app::models::Kind::Table,
        meta: facts
    })
    .await?;

    let offered = newer(&app, &made, &author).await;
    let said: Vec<&Value> = offered.as_object().expect("offers").values().collect();
    assert_eq!(said, [&json!({ "from": old.id, "no_map": 2 })]);

    Ok(())
}

/// A NetCDF file of these variables, each with its time steps.
async fn netcdf_of(
    dataset: &app::models::Dataset,
    variables: &[(&str, &[&str])],
) -> laravel::Result<app::models::DatasetVersion> {
    let variables: Vec<Value> = variables
        .iter()
        .map(|(name, times)| {
            json!({ "name": name, "title": name, "unit": null, "level": null, "min": 0.0, "max": 1.0, "times": times })
        })
        .collect();
    let facts = json!({
        "bands": 1, "dtype": "float32", "nodata": null, "alpha": false, "min": 0.0, "max": 1.0,
        "minzoom": 0, "maxzoom": 4, "bounds": [-25.0, 34.0, 45.0, 72.0],
        "source": { "crs": "EPSG:4326", "bands": 1, "width": 10, "height": 10, "pixel_size": [1.0, 1.0] },
        "series": { "variables": variables },
    });
    let mut version = support::version_of(dataset).await?;
    laravel::model::update!(version {
        kind: app::models::Kind::Raster,
        meta: facts
    })
    .await?;

    Ok(version)
}

#[laravel::test]
async fn a_variable_and_a_time_are_found_again_by_their_names(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let old = netcdf_of(&dataset, &[("rain", &["2001", "2002"]), ("heat", &["2001", "2002"])]).await?;
    let content = json!({ "title": "Rain", "layers": [
        { "id": "a", "version_id": old.id, "variable": 1, "step": 1 },
    ] });
    let made = draft_by(&author, PresentationKind::Map, &content).await?;

    netcdf_of(&dataset, &[("heat", &["2002", "2003"])]).await?;
    let offered = newer(&app, &made, &author).await;
    let layer = offered
        .as_object()
        .and_then(|all| all.values().next())
        .expect("one offer");
    assert_eq!(
        (&layer["take"]["variable"], &layer["take"]["step"]),
        (&json!(0), &json!(0))
    );
    assert_eq!(layer["steps"], 2);
    assert_eq!(layer["left_out"], json!([]));

    netcdf_of(&dataset, &[("wind", &["2001"])]).await?;
    let offered = newer(&app, &made, &author).await;
    let layer = offered
        .as_object()
        .and_then(|all| all.values().next())
        .expect("one offer");
    assert_eq!(
        layer["left_out"],
        json!([
            "The new version has no variable “heat”.",
            "The new version has no map for 2002."
        ])
    );

    Ok(())
}

#[laravel::test]
async fn parts_and_variables_that_are_gone_are_said_once(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let (netcdf, vector) = (dataset_of(&author).await?, dataset_of(&author).await?);
    let series = netcdf_of(&netcdf, &[("heat", &["2001"])]).await?;
    let file = vector_of(&vector).await?;
    let content = json!({ "title": "Rain", "layers": [
        { "id": "a", "version_id": series.id },
        { "id": "b", "version_id": file.id, "off": ["places"], "style": { "type": "vector", "layers": [
            { "layer": "places", "mode": "single", "colour": "#ff0000", "stops": [], "popup": [] },
        ] } },
    ] });
    let made = draft_by(&author, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    save(&app, &made, &author, 0, &content).await.assert_ok();

    // One file with one map takes the place of the NetCDF file, and the part has another name.
    let mut single = netcdf_of(&netcdf, &[]).await?;
    let mut facts = single.meta.clone().expect("facts");
    facts.as_object_mut().expect("facts").remove("series");
    laravel::model::update!(single { meta: facts }).await?;
    let mut renamed = vector_of(&vector).await?;
    let mut facts = renamed.meta.clone().expect("facts");
    facts["layers"][0]["name"] = json!("towns");
    laravel::model::update!(renamed { meta: facts }).await?;

    let offered = newer(&app, &made, &author).await;
    let mut notes: Vec<&Value> = offered
        .as_object()
        .expect("offers")
        .values()
        .map(|one| &one["left_out"])
        .collect();
    notes.sort_by_key(|note| note.to_string());
    assert_eq!(
        json!(notes),
        json!([
            ["The file has no layer “places”."],
            ["The new version has no variable “heat”."]
        ])
    );

    Ok(())
}

#[laravel::test]
async fn a_raster_that_cannot_be_read_now_is_not_offered_to_a_coloured_layer(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let mut old = netcdf_of(&dataset, &[]).await?;
    let mut facts = old.meta.clone().expect("facts");
    facts.as_object_mut().expect("facts").remove("series");
    laravel::model::update!(old { meta: facts.clone() }).await?;
    let style = json!({ "type": "ramp", "min": 0.0, "max": 1.0, "ramp": "magma" });
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": old.id, "style": style }] });
    let made = draft_by(&author, PresentationKind::Map, &content).await?;
    // Has facts, and no stored file to open.
    let mut new = support::version_of(&dataset).await?;
    laravel::model::update!(new {
        kind: app::models::Kind::Raster,
        meta: facts
    })
    .await?;

    assert_eq!(newer(&app, &made, &author).await, json!({}));

    Ok(())
}
