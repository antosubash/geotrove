//! A table that made no points: its owner chooses the columns, and it is converted again.

mod support;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use app::models::{DatasetVersion, Kind, Status, User};
use app::services::conversions::remove_maps_if_failed;
use app::services::large_files::LargeFiles;
use laravel::model::update;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::converter::{Converter, fresh, give, send, work};
use support::{dataset_of, user, version_with};

const REASON: &str = "This file has no coordinate columns. Name them longitude and latitude, lon and lat, or x and y";

async fn page(app: &Application, person: &User, version: &DatasetVersion) -> Value {
    let response = app
        .get(format!("/datasets/{}", version.dataset_id))
        .header("x-inertia", "true")
        .header("x-requested-with", "XMLHttpRequest")
        .acting_as(person)
        .await;
    response.assert_ok();
    serde_json::from_str::<Value>(&response.text()).unwrap()["props"]["uploads"]["latest"].clone()
}

#[laravel::test]
async fn the_owner_chooses_the_columns_and_the_file_is_converted_again() -> laravel::Result<()> {
    let orders = Arc::new(Mutex::new(Vec::new()));
    let seen = orders.clone();
    let converter = Converter::start(move |folder| {
        let order: Value = serde_json::from_slice(&fs::read(folder.join("job.json")).unwrap()).unwrap();
        seen.lock().unwrap().push(order);
        give(
            folder,
            &json!({"ok": false, "reason": REASON, "columns": ["Ort", " east", "north "]}),
        )
    });
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let mut version = version_with(&app, &dataset_of(&owner).await?, "places.csv", &csv).await?;
        update!(version {
            kind: Kind::Vector,
            status: Status::Converting,
            released_at: None,
        })
        .await?;
        send(&version).await?;
        work(&app).await;

        let latest = page(&app, &owner, &version).await;
        assert_eq!(latest["status"], "failed");
        assert_eq!(latest["points_from"]["columns"], json!(["Ort", " east", "north "]));

        let url = format!("/versions/{}/coordinates", version.id);
        let choose = async |longitude: &str, latitude: &str| {
            app.post(url.clone())
                .json(json!({"longitude_column": longitude, "latitude_column": latitude}))
                .acting_as(&owner)
                .await
        };
        choose(" east", "gone").await.assert_status(422);
        choose(" east", " east").await.assert_status(422);
        assert_eq!(fresh(&version).await?.status, Status::Failed);

        choose(" east", "north ").await.assert_status(302);
        let again = fresh(&version).await?;
        assert_eq!((again.status, again.failure_reason), (Status::Converting, None));
        // Not while it is being converted.
        choose("north ", " east").await.assert_status(409);

        work(&app).await;
        let orders = orders.lock().unwrap().clone();
        assert_eq!(orders.len(), 2);
        assert_eq!(orders[0].get("coordinates"), None);
        assert_eq!(orders[1]["coordinates"], json!([" east", "north "]));
        let latest = page(&app, &owner, &version).await;
        assert_eq!(latest["points_from"]["chosen"], json!([" east", "north "]));
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn the_clean_up_keeps_the_maps_of_a_version_that_is_converted_again(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let mut version = version_with(&app, &dataset_of(&owner).await?, "places.csv", &file).await?;
    let key = format!("derived/{}/map.pmtiles", version.id);
    storage::disk("s3")?.put(&key, "a map").await?;
    let files = app.resolve::<LargeFiles>().await;

    update!(version {
        status: Status::Converting
    })
    .await?;
    assert!(!remove_maps_if_failed(&files, version.id, None).await?);
    assert!(storage::disk("s3")?.exists(&key).await?);

    update!(version { status: Status::Failed }).await?;
    remove_maps_if_failed(&files, version.id, None).await?;
    assert!(!storage::disk("s3")?.exists(&key).await?);

    Ok(())
}
