//! A table that made no points: its owner chooses the columns, and it is converted again.

mod support;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use app::models::{Attachment, DatasetVersion, Kind, Status, User};
use app::services::conversions::remove_maps_if_failed;
use app::services::imports;
use app::services::large_files::LargeFiles;
use app::services::storage_use;
use laravel::model::{create, update};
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

/// A table's columns may be places after all. What others saw stays, so the map is a new version.
#[laravel::test]
async fn choosing_columns_of_a_ready_table_makes_a_new_version() -> laravel::Result<()> {
    let orders = Arc::new(Mutex::new(Vec::new()));
    let seen = orders.clone();
    let converter = Converter::start(move |folder| {
        let order: Value = serde_json::from_slice(&fs::read(folder.join("job.json")).unwrap()).unwrap();
        seen.lock().unwrap().push(order);
        give(
            folder,
            &json!({"ok": false, "reason": REASON, "columns": ["code", "people"]}),
        )
    });
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let dataset = dataset_of(&owner).await?;
        let mut table = version_with(&app, &dataset, "population.csv", &csv).await?;
        // Where an upload keeps its file.
        let key = format!("originals/{}/source.csv", table.id);
        app.resolve::<LargeFiles>().await.store_file(&key, &csv).await?;
        update!(table {
            original_key: key,
            kind: Kind::Table,
            points_from: json!({"columns": ["code", "people"], "chosen": null}),
            // An assistant uploaded it, and nobody has released it yet.
            needs_release: true,
            released_at: None,
        })
        .await?;

        // Came with the file, as from Zenodo.
        create!(Attachment {
            id: laravel::str::uuid7(),
            version_id: table.id,
            name: "README.txt",
            size_bytes: 7,
            checksum: "0".repeat(32),
            key: format!("attachments/{}/readme/file", table.id),
        })
        .await?;
        let url = format!("/versions/{}/coordinates", table.id);
        let body = json!({"longitude_column": "code", "latitude_column": "people"});
        // A file that was withdrawn is not to be served again under another number.
        update!(table {
            withdrawn_at: laravel::now(),
        })
        .await?;
        app.post(url.clone())
            .json(body.clone())
            .acting_as(&owner)
            .await
            .assert_status(409);
        update!(table { withdrawn_at: None }).await?;
        app.post(url.clone())
            .json(body.clone())
            .acting_as(&owner)
            .await
            .assert_status(302);

        let new = DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::number.eq(table.number + 1))
            .first()
            .await?
            .expect("a new version");
        assert_eq!((new.kind, new.status), (Kind::Vector, Status::Converting));
        assert_eq!(
            (&new.original_key, &new.original_name, new.size_bytes, new.released_at),
            (&table.original_key, &table.original_name, table.size_bytes, None)
        );
        // Or it could be released without anyone having looked at what the assistant uploaded.
        assert!(new.needs_release);
        let before = fresh(&table).await?;
        assert_eq!((before.kind, before.status), (Kind::Table, Status::Ready));
        // The two share one file, which the owner has no more of than before.
        assert_eq!(storage_use::in_total().await?.originals, table.size_bytes + 7);
        // The other files stay with the dataset once the new version is the one shown.
        let [old] = &imports::attachments_of(table.id).await?[..] else {
            panic!("one attachment before");
        };
        let [copy] = &imports::attachments_of(new.id).await?[..] else {
            panic!("one attachment after");
        };
        assert_eq!(
            (&copy.name, &copy.key, copy.size_bytes),
            (&old.name, &old.key, old.size_bytes)
        );

        // Not for a version that a newer one has replaced.
        app.post(url).json(body).acting_as(&owner).await.assert_status(409);

        work(&app).await;
        let orders = orders.lock().unwrap().clone();
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0]["coordinates"], json!(["code", "people"]));
        converter.assert_clean().await
    })
    .await
}

/// Columns chosen the wrong way round still give points, so they can be chosen again.
#[laravel::test]
async fn columns_chosen_wrongly_can_be_chosen_again() -> laravel::Result<()> {
    let converter = Converter::start(|folder| give(folder, &json!({"ok": false, "reason": REASON})));
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let dataset = dataset_of(&owner).await?;
        let mut points = version_with(&app, &dataset, "places.csv", &csv).await?;
        update!(points {
            kind: Kind::Vector,
            points_from: json!({"columns": ["x1", "y1"], "chosen": ["y1", "x1"]}),
        })
        .await?;
        let url = format!("/versions/{}/coordinates", points.id);
        let choose = async |longitude: &str, latitude: &str| {
            app.post(url.clone())
                .json(json!({"longitude_column": longitude, "latitude_column": latitude}))
                .acting_as(&owner)
                .await
        };
        assert_eq!(
            page(&app, &owner, &points).await["points_from"]["chosen"],
            json!(["y1", "x1"])
        );
        // The same again would only be the same map under another number.
        choose("y1", "x1").await.assert_status(422);
        // Another map takes about as much room as this one, and could otherwise be asked for without end.
        update!(points {
            derived_bytes: Some(1000)
        })
        .await?;
        let mut limited = owner.clone();
        update!(limited {
            storage_limit: Some(100)
        })
        .await?;
        choose("x1", "y1").await.assert_status(422);
        update!(limited { storage_limit: None }).await?;
        choose("x1", "y1").await.assert_status(302);

        let new = DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::number.eq(points.number + 1))
            .first()
            .await?
            .expect("a new version");
        assert_eq!((new.kind, new.status), (Kind::Vector, Status::Converting));
        assert_eq!(
            new.columns_to_choose().and_then(|from| from.chosen),
            Some(["x1".into(), "y1".into()])
        );
        assert_eq!(fresh(&points).await?.status, Status::Ready);
        Ok(())
    })
    .await
}

/// Where the names of the columns said which hold the places, nothing was chosen, and there is nothing to change.
#[laravel::test]
async fn columns_found_by_their_names_are_not_offered(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let mut points = version_with(&app, &dataset_of(&owner).await?, "places.csv", &csv).await?;
    update!(points {
        kind: Kind::Vector,
        points_from: json!({"columns": ["lon", "lat"], "chosen": null}),
    })
    .await?;
    assert_eq!(page(&app, &owner, &points).await["points_from"], Value::Null);
    app.post(format!("/versions/{}/coordinates", points.id))
        .json(json!({"longitude_column": "lat", "latitude_column": "lon"}))
        .acting_as(&owner)
        .await
        .assert_status(409);
    Ok(())
}
