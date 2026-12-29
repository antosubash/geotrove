//! The part of the dataset page that says how to open the dataset in QGIS and other programs.
mod support;

use app::models::{AgreedAccess, Dataset, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::raster::{elevation, raster_version};
use support::{administrator, dataset_of, user, vector};

async fn programs(app: &Application, viewer: &User, dataset: &Dataset) -> Value {
    let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(viewer).await;
    page.assert_ok().assert_inertia().page().props["programs"].clone()
}

#[laravel::test]
async fn a_raster_is_opened_as_a_map_service(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut dataset = dataset_of(&owner).await?;
    assert_eq!(programs(&app, &owner, &dataset).await, Value::Null);

    let (_folder, file) = elevation();
    raster_version(&app, &dataset, &file).await?;
    let shown = programs(&app, &owner, &dataset).await;
    assert_eq!(shown["kind"], "raster");
    let address = shown["address"].as_str().expect("an address");
    assert!(address.ends_with(&format!("/api/datasets/{}/wmts", dataset.id)));
    assert!(address.starts_with("http"), "{address}");
    assert_eq!(shown["needs_token"], true);

    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    assert_eq!(programs(&app, &owner, &dataset).await["needs_token"], false);

    Ok(())
}

#[laravel::test]
async fn a_vector_file_is_opened_with_its_attributes(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let (_folder, file) = vector::cities();
    let mut version = vector::vector_version(&app, &dataset, &file).await?;

    // A file from before its shapes could be served has only map tiles.
    let shown = programs(&app, &owner, &dataset).await;
    assert_eq!(shown["kind"], "tiles");
    let address = shown["address"].as_str().expect("an address");
    assert!(address.ends_with(&format!("/api/versions/{}/vector/{{z}}/{{x}}/{{y}}", version.id)));
    assert_eq!(shown["zoom"], json!([0, vector::ZOOM]));

    vector::add_features(&app, &mut version).await?;
    let shown = programs(&app, &owner, &dataset).await;
    assert_eq!(shown["kind"], "features");
    let address = shown["address"].as_str().expect("an address");
    assert!(address.ends_with(&format!("/api/datasets/{}/features", dataset.id)));

    // The address gives the newest released version, and none while that one is withdrawn.
    update!(version {
        withdrawn_at: Some(laravel::now())
    })
    .await?;
    assert_eq!(programs(&app, &owner, &dataset).await, Value::Null);

    Ok(())
}

#[laravel::test]
async fn an_administrators_hour_leads_to_no_program(app: Application) -> laravel::Result<()> {
    let (owner, admin) = (user().await?, administrator().await?);
    let dataset = dataset_of(&owner).await?;
    let (_folder, file) = elevation();
    raster_version(&app, &dataset, &file).await?;
    app.post(format!("/admin/datasets/{}/openings", dataset.id))
        .form([("reason", "The owner is ill, and a paper needs the numbers.")])
        .acting_as(&admin)
        .await;

    // A token of theirs would get nothing, so the page does not send them to make one.
    assert_eq!(programs(&app, &admin, &dataset).await, Value::Null);
    assert_eq!(programs(&app, &owner, &dataset).await["kind"], "raster");

    Ok(())
}
