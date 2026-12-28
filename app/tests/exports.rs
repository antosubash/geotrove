//! Downloads of vector data as CSV and GeoJSON. `crates/tables/tests` compares what is in them with GDAL's reading,
//! and the access tests say who gets one.
mod support;

use app::models::{AccessLog, Action, Dataset, DatasetVersion, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::{dataset_of, editor, grant, in_days, raster, user, vector};

async fn cities(app: &Application, owner: &User) -> laravel::Result<DatasetVersion> {
    let (_dir, file) = vector::cities();
    vector::vector_version(app, &dataset_of(owner).await?, &file).await
}

#[laravel::test]
async fn every_row_comes_in_both_formats_and_is_logged(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let version = cities(&app, &ada).await?;

    let csv = app
        .get(format!("/versions/{}/download/csv", version.id))
        .acting_as(&ada)
        .await;
    csv.assert_ok();
    csv.assert_header("content-type", "text/csv; charset=utf-8");
    let disposition = csv.headers()["content-disposition"].to_str().unwrap().to_owned();
    assert!(disposition.contains(".csv"), "{disposition}");
    let text = csv.text();
    let mut lines = text.split("\r\n");
    let header = lines.next().unwrap();
    assert!(
        header.starts_with("name,") && header.ends_with("(WKT, EPSG:4326)\""),
        "{header}"
    );
    assert_eq!(lines.filter(|line| !line.is_empty()).count(), 48);

    let geojson = app
        .get(format!("/versions/{}/download/geojson", version.id))
        .acting_as(&ada)
        .await;
    geojson.assert_ok();
    let geojson: Value = geojson.json();
    assert_eq!(geojson["features"].as_array().unwrap().len(), 48);
    assert_eq!(geojson["features"][0]["geometry"]["type"], "Point");

    let logged = AccessLog::query()
        .filter(AccessLog::version_id.eq(version.id) & AccessLog::action.eq(Action::Download))
        .count()
        .await?;
    assert_eq!(logged, 2);

    Ok(())
}

#[laravel::test]
async fn what_has_no_rows_or_no_such_layer_is_refused(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let mut vector = cities(&app, &ada).await?;
    app.get(format!("/versions/{}/download/csv?layer=2", vector.id))
        .acting_as(&ada)
        .await
        .assert_status(422);
    // GeoJSON holds no other system than WGS 84. CSV names the system.
    let mut facts = vector.meta.clone().expect("facts");
    facts["layers"][0]["source"]["crs"] = "EPSG:3035".into();
    update!(vector { meta: facts }).await?;
    app.get(format!("/versions/{}/download/geojson", vector.id))
        .acting_as(&ada)
        .await
        .assert_status(422);
    let csv = app
        .get(format!("/versions/{}/download/csv", vector.id))
        .acting_as(&ada)
        .await;
    assert!(csv.text().contains("(WKT, EPSG:3035)"));
    let (_dir, file) = raster::elevation();
    let raster = raster::raster_version(&app, &dataset_of(&ada).await?, &file).await?;
    app.get(format!("/versions/{}/download/csv", raster.id))
        .acting_as(&ada)
        .await
        .assert_status(422);

    Ok(())
}

/// What each format answers to one person. Nobody is a guest.
async fn answers(app: &Application, version: &DatasetVersion, person: Option<&User>) -> Vec<u16> {
    let mut answers = Vec::new();
    for format in ["csv", "geojson"] {
        let request = app.get(format!("/versions/{}/download/{format}", version.id));
        let answer = match person {
            Some(person) => request.acting_as(person).await,
            None => request.await,
        };
        answers.push(answer.status().as_u16());
    }
    answers
}

#[laravel::test]
async fn a_version_that_others_may_not_have_is_not_converted_for_them(app: Application) -> laravel::Result<()> {
    let (owner, reader, writer) = (user().await?, user().await?, user().await?);
    let mut version = cities(&app, &owner).await?;
    let mut dataset = Dataset::find_or_fail(version.dataset_id).await?;
    grant(&dataset, &reader, None).await?;
    editor(&dataset, &writer, None).await?;

    // Not public before its day.
    update!(dataset {
        public_from: in_days(1),
    })
    .await?;
    assert_eq!(answers(&app, &version, None).await, [404, 404]);
    update!(dataset {
        public_from: in_days(-1)
    })
    .await?;
    assert_eq!(answers(&app, &version, None).await, [200, 200]);

    // Not released: only those who may change the dataset have it.
    let released = version.released_at;
    update!(version { released_at: None }).await?;
    assert_eq!(answers(&app, &version, None).await, [404, 404]);
    assert_eq!(answers(&app, &version, Some(&reader)).await, [404, 404]);
    assert_eq!(answers(&app, &version, Some(&writer)).await, [200, 200]);
    assert_eq!(answers(&app, &version, Some(&owner)).await, [200, 200]);

    // Withdrawn: gone for everyone else, and asking is not logged. Who may change the dataset still has it.
    update!(version {
        released_at: released,
        withdrawn_at: laravel::now()
    })
    .await?;
    let logged = || AccessLog::query().filter(AccessLog::version_id.eq(version.id)).count();
    let before = logged().await?;
    assert_eq!(answers(&app, &version, None).await, [410, 410]);
    assert_eq!(answers(&app, &version, Some(&reader)).await, [410, 410]);
    assert_eq!(logged().await?, before);
    assert_eq!(answers(&app, &version, Some(&writer)).await, [200, 200]);
    assert_eq!(answers(&app, &version, Some(&owner)).await, [200, 200]);

    Ok(())
}
