mod support;

use std::time::Duration;

use app::jobs::ConvertVersion;
use app::models::{Dataset, DatasetVersion, Kind, Status, User};
use app::services::large_files::{LargeFiles, PART_SIZE};
use app::services::uploads::give_up_abandoned;
use laravel::axum::body::{Body, Bytes};
use laravel::axum::http::Request;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{queue, stream};
use support::{dataset_of, people, user, version_of};
use tower::ServiceExt;

const TIFF: &[u8] = include_bytes!("../../tests/data/elevation-float32.tif");

async fn announce(app: &Application, owner: &User, dataset: &Dataset, name: &str, size: u64) -> TestResponse {
    app.post(format!("/datasets/{}/versions", dataset.id))
        .json(json!({ "name": name, "size": size }))
        .acting_as(owner)
        .await
}

/// An upload that waits for its parts.
async fn upload(app: &Application, owner: &User, name: &str, size: u64) -> laravel::Result<DatasetVersion> {
    let dataset = dataset_of(owner).await?;
    announce(app, owner, &dataset, name, size).await.assert_ok();
    DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id))
        .first_or_fail()
        .await
}

async fn put(app: &Application, owner: &User, version: &DatasetVersion, number: &str, body: &[u8]) -> TestResponse {
    app.put(format!("/versions/{}/parts/{number}", version.id))
        .header("accept", "application/json")
        .header("content-length", body.len().to_string())
        .body(body.to_vec())
        .acting_as(owner)
        .await
}

async fn complete(app: &Application, owner: &User, version: &DatasetVersion) -> TestResponse {
    app.post(format!("/versions/{}/complete", version.id))
        .header("accept", "application/json")
        .acting_as(owner)
        .await
}

async fn give_up(app: &Application, owner: &User, version: &DatasetVersion) -> TestResponse {
    app.delete(format!("/versions/{}/upload", version.id))
        .header("accept", "application/json")
        .acting_as(owner)
        .await
}

async fn status_of(version: &DatasetVersion) -> laravel::Result<Status> {
    Ok(DatasetVersion::find_or_fail(version.id).await?.status)
}

#[laravel::test]
async fn an_upload_becomes_the_original_and_is_sent_to_be_converted(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;

    let started = announce(&app, &owner, &dataset, "Elevation.TIFF", TIFF.len() as u64).await;
    started.assert_ok();
    let version = DatasetVersion::query().first_or_fail().await?;
    assert_eq!(
        started.json(),
        json!({ "version_id": version.id, "part_size": PART_SIZE })
    );
    assert_eq!((version.number, version.kind), (1, Kind::Raster));
    assert_eq!(version.status, Status::Uploading);
    assert_eq!(version.original_key, format!("originals/{}/source.tif", version.id));
    assert_eq!(version.original_name, "Elevation.TIFF");

    let parts = app.get(format!("/versions/{}/parts", version.id)).acting_as(&owner);
    assert_eq!(parts.await.json(), json!([]));
    put(&app, &owner, &version, "1", TIFF).await.assert_no_content();
    let all = json!([{ "number": 1, "size": TIFF.len() }]);
    let parts = async || {
        app.get(format!("/versions/{}/parts", version.id))
            .acting_as(&owner)
            .await
            .json()
    };
    assert_eq!(parts().await, all);

    // Also when the browser never saw the answer and asks again.
    for _ in 0..2 {
        complete(&app, &owner, &version).await.assert_no_content();
        assert_eq!(status_of(&version).await?, Status::Converting);
        assert_eq!(parts().await, all);
    }
    queue.assert_pushed_times::<ConvertVersion>(1);
    queue.assert_pushed_where::<ConvertVersion>(|job| job.version_id == version.id);

    let files = app.resolve::<LargeFiles>().await;
    let stored = files.read(&version.original_key, 0..TIFF.len() as u64).await?;
    assert_eq!(stored.collect().await?.to_vec(), TIFF);

    announce(&app, &owner, &dataset, "roads.gpkg", 5).await.assert_ok();
    let second = DatasetVersion::query()
        .filter(DatasetVersion::number.eq(2))
        .first_or_fail()
        .await?;
    assert_eq!(second.kind, Kind::Vector);
    assert_eq!(second.original_key, format!("originals/{}/source.gpkg", second.id));
    Ok(())
}

#[laravel::test]
async fn every_vector_format_is_taken(app: Application) -> laravel::Result<()> {
    let owner = user().await?;

    for (name, extension) in [
        ("countries.shp.ZIP", "zip"),
        ("rivers.geojson", "geojson"),
        ("rivers.json", "geojson"),
        ("cities.csv", "csv"),
        ("cities.parquet", "parquet"),
    ] {
        let version = upload(&app, &owner, name, 5).await?;
        let key = format!("originals/{}/source.{extension}", version.id);
        assert_eq!((version.kind, version.original_key), (Kind::Vector, key), "{name}");
    }

    Ok(())
}

#[laravel::test]
async fn other_files_and_impossible_sizes_are_refused(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;

    for name in ["sea-surface-temperature.nc", "tif", "map.tif.exe", "map"] {
        let refused = announce(&app, &owner, &dataset, name, 5).await;
        assert_eq!(refused.status(), 422, "{name}");
        assert_eq!(
            refused.json()["errors"]["name"][0],
            "Upload a GeoTIFF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON or CSV file"
        );
    }
    let empty = announce(&app, &owner, &dataset, "map.tif", 0).await;
    assert_eq!(empty.json()["errors"]["size"][0], "This file is empty");
    for size in [json!(-1), json!(1.5), json!("many"), json!(null)] {
        let refused = app
            .post(format!("/datasets/{}/versions", dataset.id))
            .json(json!({ "name": "map.tif", "size": size }))
            .acting_as(&owner)
            .await;
        assert_eq!(refused.status(), 422, "{size}");
    }
    assert_eq!(DatasetVersion::query().count().await?, 0);
    Ok(())
}

fn with_limit(limit: &str) -> laravel::foundation::ApplicationBuilder {
    app::testing::configure().with_env("UPLOAD_MAX_BYTES", limit)
}

fn default_limit() -> Application {
    // An empty setting, as Docker Compose passes it, counts as none.
    with_limit("").create()
}

fn small_limit() -> Application {
    with_limit("2000").create()
}

#[laravel::test(app = default_limit)]
async fn without_a_setting_the_limit_is_1_gb(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;

    let refused = announce(&app, &owner, &dataset, "map.tif", 1_000_000_001).await;
    assert_eq!(refused.json()["errors"]["size"][0], "Files can be at most 1 GB");
    announce(&app, &owner, &dataset, "map.tif", 1_000_000_000)
        .await
        .assert_ok();
    let version = DatasetVersion::query().first_or_fail().await?;
    give_up(&app, &owner, &version).await.assert_no_content();
    Ok(())
}

#[laravel::test(app = small_limit)]
async fn the_limit_can_be_set(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;

    let refused = announce(&app, &owner, &dataset, "map.tif", 2001).await;
    assert_eq!(refused.json()["errors"]["size"][0], "Files can be at most 2 KB");
    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("upload_limit", json!({ "max_bytes": 2000, "max_size": "2 KB" }));
    announce(&app, &owner, &dataset, "map.tif", 2000).await.assert_ok();
    Ok(())
}

#[test]
fn the_app_does_not_start_with_a_limit_that_cannot_work() {
    let most = 10_000 * PART_SIZE;
    for limit in ["0", "-1", "1 GB", "1.5", &(most + 1).to_string()] {
        let error = with_limit(limit).try_create().map(drop).unwrap_err().to_string();
        assert!(error.contains("UPLOAD_MAX_BYTES"), "{limit}: {error}");
    }
    assert!(with_limit(&most.to_string()).try_create().is_ok());
}

#[laravel::test]
async fn only_the_owner_can_upload(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    announce(&app, &people.owner, &people.dataset, "map.tif", 5)
        .await
        .assert_ok();
    let version = DatasetVersion::query().first_or_fail().await?;
    let mut refused = people.refused;
    refused.push(("colleague", Some(people.colleague)));

    for (who, person) in &refused {
        // A wrong form or part number must not answer differently either.
        for request in [
            app.post(format!("/datasets/{}/versions", people.dataset.id))
                .json(json!({ "name": "map.tif", "size": 5 })),
            app.post(format!("/datasets/{}/versions", people.dataset.id))
                .json(json!({ "name": "map.zip" })),
            app.get(format!("/versions/{}/parts", version.id)),
            app.put(format!("/versions/{}/parts/1", version.id)).body("hello"),
            app.put(format!("/versions/{}/parts/99", version.id)).body("hello"),
            app.post(format!("/versions/{}/complete", version.id)),
            app.delete(format!("/versions/{}/upload", version.id)),
        ] {
            let response = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            assert_eq!(response.status(), 404, "{who}");
        }
    }

    let files = app.resolve::<LargeFiles>().await;
    let parts = files
        .parts(&version.original_key, version.upload_id.as_deref().unwrap())
        .await?;
    assert_eq!(parts, Some(vec![]));
    assert_eq!(DatasetVersion::query().count().await?, 1);
    give_up(&app, &people.owner, &version).await.assert_no_content();
    Ok(())
}

#[laravel::test]
async fn parts_that_cannot_belong_to_the_file_are_refused(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = upload(&app, &owner, "map.tif", PART_SIZE + 1).await?;

    for number in ["0", "-1", "3", "99999999999", "one"] {
        put(&app, &owner, &version, number, b"x").await.assert_not_found();
    }
    let too_large = vec![0; PART_SIZE as usize + 1];
    assert_eq!(put(&app, &owner, &version, "1", &too_large).await.status(), 413);
    put(&app, &owner, &version, "2", b"x").await.assert_no_content();

    let parts = app
        .get(format!("/versions/{}/parts", version.id))
        .acting_as(&owner)
        .await;
    assert_eq!(parts.json(), json!([{ "number": 2, "size": 1 }]));
    give_up(&app, &owner, &version).await.assert_no_content();
    Ok(())
}

#[laravel::test]
async fn a_file_with_missing_or_wrong_parts_is_not_completed(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let owner = user().await?;
    let version = upload(&app, &owner, "map.tif", PART_SIZE + 5).await?;
    let first = vec![7; PART_SIZE as usize];

    assert_eq!(complete(&app, &owner, &version).await.status(), 409);
    put(&app, &owner, &version, "2", b"hello").await.assert_no_content();
    assert_eq!(
        complete(&app, &owner, &version).await.status(),
        409,
        "part 1 is missing"
    );
    put(&app, &owner, &version, "1", &first[1..]).await.assert_no_content();
    assert_eq!(
        complete(&app, &owner, &version).await.status(),
        409,
        "part 1 is too short"
    );
    put(&app, &owner, &version, "1", &first).await.assert_no_content();
    put(&app, &owner, &version, "2", b"hello!").await.assert_no_content();
    assert_eq!(
        complete(&app, &owner, &version).await.status(),
        409,
        "part 2 is too long"
    );
    assert_eq!(status_of(&version).await?, Status::Uploading);
    queue.assert_nothing_pushed();

    put(&app, &owner, &version, "2", b"hello").await.assert_no_content();
    complete(&app, &owner, &version).await.assert_no_content();
    queue.assert_pushed_times::<ConvertVersion>(1);
    Ok(())
}

#[laravel::test]
async fn completing_continues_after_the_storage_had_finished(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let owner = user().await?;
    let version = upload(&app, &owner, "map.tif", 5).await?;
    put(&app, &owner, &version, "1", b"hello").await.assert_no_content();

    // As if the app had stopped before it could save the status.
    let files = app.resolve::<LargeFiles>().await;
    let upload_id = version.upload_id.as_deref().unwrap();
    let parts = files.parts(&version.original_key, upload_id).await?.unwrap();
    files.complete(&version.original_key, upload_id, &parts).await?;

    let parts = app
        .get(format!("/versions/{}/parts", version.id))
        .acting_as(&owner)
        .await;
    assert_eq!(parts.json(), json!([{ "number": 1, "size": 5 }]));
    complete(&app, &owner, &version).await.assert_no_content();
    assert_eq!(status_of(&version).await?, Status::Converting);
    queue.assert_pushed_times::<ConvertVersion>(1);
    Ok(())
}

#[laravel::test]
async fn a_finished_version_stays_as_it_is(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let owner = user().await?;
    let mut version = version_of(&dataset_of(&owner).await?).await?;

    for status in [Status::Ready, Status::Failed] {
        update!(version { status: status }).await?;
        complete(&app, &owner, &version).await.assert_no_content();
        assert_eq!(give_up(&app, &owner, &version).await.status(), 409);
        let late = put(&app, &owner, &version, "1", b"x").await;
        assert_eq!(late.status(), 409);
        assert_eq!(late.json()["message"], "This upload has already finished.");
        assert_eq!(status_of(&version).await?, status);
    }
    queue.assert_nothing_pushed();
    Ok(())
}

#[laravel::test]
async fn giving_up_removes_the_version_and_its_parts(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = upload(&app, &owner, "map.tif", 5).await?;
    put(&app, &owner, &version, "1", b"hello").await.assert_no_content();

    give_up(&app, &owner, &version).await.assert_no_content();

    let files = app.resolve::<LargeFiles>().await;
    let parts = files
        .parts(&version.original_key, version.upload_id.as_deref().unwrap())
        .await?;
    assert_eq!(parts, None);
    assert_eq!(DatasetVersion::query().count().await?, 0);
    put(&app, &owner, &version, "1", b"hello").await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn an_upload_that_the_storage_lost_says_so(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = upload(&app, &owner, "map.tif", 5).await?;
    app.resolve::<LargeFiles>()
        .await
        .abort_unfinished(&version.original_key)
        .await?;

    let list = app
        .get(format!("/versions/{}/parts", version.id))
        .header("accept", "application/json")
        .acting_as(&owner)
        .await;
    assert_eq!(list.status(), 409);
    let late = put(&app, &owner, &version, "1", b"hello").await;
    assert_eq!(late.status(), 409);
    assert_eq!(late.json()["message"], "This upload has ended. Start it again.");
    assert_eq!(complete(&app, &owner, &version).await.status(), 409);
    give_up(&app, &owner, &version).await.assert_no_content();
    Ok(())
}

#[laravel::test]
async fn abandoned_uploads_are_removed_after_a_week_without_a_new_part(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let owner = user().await?;
    let files = app.resolve::<LargeFiles>().await;
    let (empty, begun, stored) = (
        upload(&app, &owner, "empty.tif", 5).await?,
        upload(&app, &owner, "begun.tif", 5).await?,
        upload(&app, &owner, "stored.tif", 5).await?,
    );
    let ready = version_of(&dataset_of(&owner).await?).await?;
    for version in [&begun, &stored] {
        put(&app, &owner, version, "1", b"hello").await.assert_no_content();
    }
    let parts = files
        .parts(&stored.original_key, stored.upload_id.as_deref().unwrap())
        .await?
        .unwrap();
    files
        .complete(&stored.original_key, stored.upload_id.as_deref().unwrap(), &parts)
        .await?;

    app.command("uploads:clean").await.assert_successful();
    assert_eq!(DatasetVersion::query().count().await?, 4);

    // `begun` is older than the date, but its part is not.
    let hour_ago = laravel::now().minus(1.hours());
    DatasetVersion::query()
        .filter(DatasetVersion::id.eq(begun.id))
        .update()
        .created_at(laravel::now().minus(30.days()))
        .await?;
    assert_eq!(give_up_abandoned(&files, hour_ago.into()).await?, 0);

    app.travel(8.days());
    app.command("uploads:clean").await.assert_successful();

    for version in [&empty, &begun] {
        assert!(DatasetVersion::find(version.id).await?.is_none());
        let parts = files
            .parts(&version.original_key, version.upload_id.as_deref().unwrap())
            .await?;
        assert_eq!(parts, None);
    }
    // Only its last step was missing, so it is finished instead.
    assert_eq!(status_of(&stored).await?, Status::Converting);
    assert_eq!(status_of(&ready).await?, Status::Ready);
    queue.assert_pushed_times::<ConvertVersion>(1);
    Ok(())
}

/// Through the app's own router, because the test client sends a body all at once.
#[laravel::test]
async fn a_part_may_take_longer_than_other_requests(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let owner = user().await?;
    let version = upload(&app, &owner, "map.tif", 8).await?;
    let session = app
        .post("/login")
        .form([("email", owner.email.as_str()), ("password", "password")])
        .await;
    session.assert_redirect();
    let cookies: Vec<_> = session
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|cookie| cookie.to_str().ok()?.split(';').next())
        .collect();
    let body = Body::from_stream(stream::stream! {
        yield Ok::<_, std::io::Error>(Bytes::from("slow"));
        tokio::time::sleep(Duration::from_secs(40)).await;
        yield Ok(Bytes::from("part"));
    });
    let request = Request::put(format!("/versions/{}/parts/1", version.id))
        .header("host", "localhost")
        .header("cookie", cookies.join("; "))
        // As browsers mark requests from the app's own pages.
        .header("sec-fetch-site", "same-origin")
        .header("content-length", "8")
        .body(body)?;
    let response = app.clone().into_router().oneshot(request).await?;

    assert_eq!(response.status(), 204);
    complete(&app, &owner, &version).await.assert_no_content();
    Ok(())
}
