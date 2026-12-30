//! Imports from a stand-in for Zenodo. `fixtures/zenodo-record.json` is what Zenodo itself answered
//! on 27 December 2026 for the record 7254221. Only the names of its authors are invented.

mod support;

use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::Path;

use app::jobs::{ConvertVersion, ImportZenodo};
use app::mail::FileFailedEmail;
use app::models::{AccessLog, Attachment, Dataset, DatasetVersion, Kind, Status, User, ZenodoImport};
use app::services::imports::remove_leftovers;
use app::services::large_files::{LargeFiles, PART_SIZE};
use app::services::zenodo::{Zenodo, guarded_client, record_id};
use laravel::axum::body::Body;
use laravel::http::client::{self, HttpFake, Request};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{db, mail, queue};
use md5::{Digest, Md5};
use serde_json::Value;
use support::{comparable, grant, people, user};

const TIFF: &[u8] = include_bytes!("../../tests/data/elevation-float32.tif");
const README: &[u8] = b"Heights in metres.\nMeasured once.\n";
const RECORD: &str = include_str!("fixtures/zenodo-record.json");
const ID: i64 = 7_254_221;
const PAGE: &str = "/imports/zenodo";

fn md5(bytes: &[u8]) -> String {
    Md5::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn file(name: &str, bytes: &[u8]) -> Value {
    // The link leads elsewhere, to show that nobody follows it.
    json!({
        "key": name, "size": bytes.len(), "checksum": format!("md5:{}", md5(bytes)),
        "links": { "self": "http://169.254.169.254/latest/meta-data" },
    })
}

/// Zenodo's answer with other files.
fn record(files: Value) -> Value {
    let mut record: Value = serde_json::from_str(RECORD).unwrap();
    record["id"] = json!(ID);
    record["files"] = files;
    record
}

fn usual() -> Value {
    record(json!([file("heights.tif", TIFF), file("read me?.txt", README)]))
}

/// A Zenodo that knows one record with two files, and nothing else on the network.
fn zenodo(record: Value) -> HttpFake {
    client::fake()
        .with(
            "https://zenodo.org/api/records/7254221/files/heights.tif/content",
            client::response().body(TIFF),
        )
        .with(
            "https://zenodo.org/api/records/7254221/files/read%20me%3F.txt/content",
            client::response().body(README),
        )
        .with("https://zenodo.org/api/records/7254221", record)
        .prevent_stray_requests()
}

async fn import(app: &Application, person: &User, name: &str) -> TestResponse {
    app.post(PAGE)
        .json(json!({ "record": ID, "file": name }))
        .acting_as(person)
        .await
}

/// Starts an import whose job waits.
async fn waiting(app: &Application, owner: &User, name: &str) -> laravel::Result<DatasetVersion> {
    let _queue = queue::fake();
    import(app, owner, name).await.assert_redirect();
    DatasetVersion::query().first_or_fail().await
}

async fn fresh(version: &DatasetVersion) -> laravel::Result<DatasetVersion> {
    DatasetVersion::find_or_fail(version.id).await
}

/// Runs an import to its end, also when it fails, but converts nothing.
async fn run(app: &Application) {
    app.command("queue:work --queue=imports --stop-when-empty")
        .await
        .assert_successful();
}

fn app_with_queue() -> Application {
    app::testing::configure()
        .with_env("QUEUE_CONNECTION", "database")
        .create()
}

async fn stored(app: &Application, key: &str) -> laravel::Result<Option<u64>> {
    app.resolve::<LargeFiles>().await.size(key).await
}

async fn assert_nothing_stored(app: &Application, keys: &[&str]) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    for key in keys {
        assert_eq!(files.size(key).await?, None, "{key}");
        assert!(files.unfinished(key).await?.is_empty(), "{key}");
    }
    Ok(())
}

#[test]
fn only_a_number_leaves_the_form() {
    for typed in [
        "7254221",
        " 10.5281/zenodo.7254221 ",
        "doi:10.5281/ZENODO.7254221",
        "https://doi.org/10.5281/zenodo.7254221",
        "https://zenodo.org/records/7254221",
        "http://zenodo.org/record/7254221#files",
        "zenodo.org/records/7254221/files/a.tif?download=1",
    ] {
        assert_eq!(record_id(typed), Some(ID), "{typed}");
    }

    for typed in [
        "",
        "snow",
        "-1",
        "+1",
        "99999999999999999999",
        "10.1000/zenodo.7254221",
        "10.5281/zenodo.",
        "10.5281/zenodo.1/../2",
        "https://example.org/records/7254221",
        "https://zenodo.org.example.org/records/7254221",
        "https://zenodo.org@example.org/records/7254221",
        "https://zenodo.org:8443/records/7254221",
        "https://sandbox.zenodo.org/records/7254221",
        "ftp://zenodo.org/records/7254221",
        "https://zenodo.org/communities/7254221",
        "http://127.0.0.1/records/7254221",
        "file:///records/7254221",
    ] {
        assert_eq!(record_id(typed), None, "{typed}");
    }
}

/// The name decides nothing: what counts is where it leads.
#[laravel::test]
async fn nothing_connects_to_the_internal_network(_app: Application) -> laravel::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();

    for url in [
        format!("https://localhost:{port}/"),
        format!("http://localhost:{port}/"),
    ] {
        assert!(guarded_client().get(&url).await.is_err(), "{url}");
    }
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);

    Ok(())
}

#[laravel::test]
async fn the_file_chosen_for_the_map_is_one_that_is_surely_map_data(app: Application) -> laravel::Result<()> {
    // The page chooses the first file that can be a map.
    let names = [
        "codebook.xlsx",
        "metadata.json",
        "tiles.zip",
        "stations.csv",
        "rivers.geojson",
        "heights.tif",
        "roads.gpkg",
    ];
    let files: Vec<_> = names.iter().map(|name| file(name, TIFF)).collect();
    let _zenodo = zenodo(record(json!(files)));

    let shown = app
        .get(format!("{PAGE}?record={ID}"))
        .acting_as(&user().await?)
        .await
        .assert_inertia();
    let order = [
        "heights.tif",
        "roads.gpkg",
        "rivers.geojson",
        "metadata.json",
        "tiles.zip",
        "stations.csv",
        // More often a description of the data than the data.
        "codebook.xlsx",
    ];
    for (place, name) in order.iter().enumerate() {
        shown.equals(&format!("record.files.{place}.name"), *name);
    }

    Ok(())
}

#[laravel::test]
async fn the_page_shows_what_an_import_brings(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let large = json!({ "key": "large.tif", "size": 1_000_000_001_i64, "checksum": format!("md5:{}", md5(b"")) });
    let zenodo = zenodo(record(json!([
        file("heights.tif", TIFF),
        file("read me?.txt", README),
        large
    ])));

    let empty = app.get(PAGE).acting_as(&person).await.assert_inertia();
    empty
        .component("imports/zenodo")
        .equals("record", Value::Null)
        .equals("error", Value::Null);
    zenodo.assert_nothing_sent();

    let shown = app
        .get(format!("{PAGE}?record=https%3A%2F%2Fzenodo.org%2Frecords%2F7254221"))
        .acting_as(&person)
        .await
        .assert_inertia();
    shown
        .equals("error", Value::Null)
        .equals("record.id", ID)
        .equals("record.files.0.use", "map")
        .equals("record.files.1.use", "attachment")
        .equals("record.files.2.use", "too_large");
    zenodo.assert_sent_count(1);

    let refused = app
        .get(format!("{PAGE}?record=http%3A%2F%2F127.0.0.1%2Frecords%2F1"))
        .acting_as(&person)
        .await
        .assert_inertia();
    assert!(refused.page().props["error"].is_string());
    zenodo.assert_sent_count(1);

    Ok(())
}

#[laravel::test(app = app_with_queue)]
async fn a_record_becomes_a_private_dataset(app: Application) -> laravel::Result<()> {
    let zenodo = zenodo(usual());
    let owner = user().await?;

    let response = import(&app, &owner, "heights.tif").await;
    let dataset = Dataset::query().first_or_fail().await?;
    let page = format!("/datasets/{}", dataset.id);
    response.assert_redirect_to(&page);
    app.get(&page)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("uploads.latest.status", "importing")
        .equals("uploads.latest.is_import", true);
    app.get(&page).acting_as(&user().await?).await.assert_not_found();

    run(&app).await;

    let answer = usual();
    assert_eq!(dataset.owner_id, owner.id);
    assert_eq!(dataset.title, answer["metadata"]["title"].as_str().unwrap());
    let authors: Vec<_> = answer["metadata"]["creators"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(dataset.authors, authors.join("\n"));
    assert_eq!(dataset.licence, "CC BY 4.0");
    assert_eq!(dataset.source_doi.as_deref(), answer["doi"].as_str());
    assert_eq!(
        dataset.source_url.as_deref(),
        Some("https://zenodo.org/records/7254221")
    );

    let version = DatasetVersion::query().first_or_fail().await?;
    assert_eq!((version.status, version.kind), (Status::Converting, Kind::Raster));
    assert_eq!(version.original_name, "heights.tif");
    assert_eq!(stored(&app, &version.original_key).await?, Some(TIFF.len() as u64));
    let attachment = Attachment::query().first_or_fail().await?;
    assert_eq!(attachment.name, "read me?.txt");
    assert_eq!(stored(&app, &attachment.key).await?, Some(README.len() as u64));
    assert!(ZenodoImport::find(version.id).await?.is_none());
    let jobs = db::query!("SELECT count(*) FROM jobs WHERE queue = 'conversions'")
        .scalar::<i64>()
        .await?;
    assert_eq!(jobs, Some(1));
    zenodo.assert_not_sent(|request| !request.url().starts_with("https://zenodo.org/api/records/7254221"));

    Ok(())
}

#[laravel::test]
async fn a_real_answer_is_understood(app: Application) -> laravel::Result<()> {
    let answer: Value = serde_json::from_str(RECORD)?;
    let _zenodo = zenodo(answer.clone());

    let record = app.resolve::<Zenodo>().await.record(ID).await?;
    assert_eq!(record.id, ID);
    assert_eq!(record.title, "ESA WorldCover 10 m 2021 v200");
    assert!(record.description.contains("Land Cover Classification System"));
    assert!(
        !record.description.contains("<p>") && !record.description.contains("&nbsp;"),
        "{}",
        record.description
    );
    assert_eq!(record.authors.len(), 16);
    assert_eq!(record.keywords.len(), 6);
    assert_eq!(record.licence.as_deref(), Some("CC BY 4.0"));
    assert_eq!(record.doi.as_deref(), Some("10.5281/zenodo.7254221"));
    let files = answer["files"].as_array().unwrap();
    assert!(!files.is_empty());
    assert_eq!(record.files.len(), files.len());
    for (file, sent) in record.files.iter().zip(files) {
        assert_eq!(json!(file.name), sent["key"]);
        assert_eq!(json!(file.size), sent["size"]);
        assert_eq!(json!(format!("md5:{}", file.checksum)), sent["checksum"]);
    }

    Ok(())
}

#[laravel::test]
async fn text_from_zenodo_is_cleaned(app: Application) -> laravel::Result<()> {
    let mut answer = usual();
    let names: Vec<_> = (0..60)
        .map(|number| json!({ "name": format!("Author {number}") }))
        .collect();
    answer["metadata"]["title"] = json!("Heights\u{0}\n of  the Alps");
    answer["metadata"]["description"] = json!(
        "<p>First &amp; <b>best</b>.</p><ul><li>one</li><li>two</li></ul><table><tr><td>a</td><td>b</td></tr></table><p>Second <a href=\"https://example.org\">line</a>.</p><script>alert(1)</script>"
    );
    answer["metadata"]["creators"] = json!(names);
    answer["metadata"]["keywords"] = json!(["Snow", "snow", "x".repeat(101), "ice\nwater"]);
    answer["metadata"]["license"] = Value::Null;
    let _zenodo = zenodo(answer);
    waiting(&app, &user().await?, "heights.tif").await?;

    let dataset = Dataset::query().first_or_fail().await?;
    assert_eq!(dataset.title, "Heights of the Alps");
    assert_eq!(dataset.description, "First & best.\n\none\ntwo\n\na b\n\nSecond line.");
    assert_eq!(dataset.keywords, "Snow\nice water");
    assert_eq!(dataset.licence, "Not given on Zenodo");
    let authors: Vec<_> = dataset.authors.lines().collect();
    assert_eq!(
        (authors.len(), authors[0], authors[49]),
        (50, "Author 0", "and 11 others")
    );

    Ok(())
}

#[laravel::test]
async fn a_file_that_cannot_be_the_map_is_refused_before_it_is_fetched(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let large = json!({ "key": "large.tif", "size": 1_000_000_001_i64, "checksum": format!("md5:{}", md5(b"")) });
    let zenodo = zenodo(record(json!([
        file("read me?.txt", README),
        file("empty.tif", b""),
        large
    ])));
    let queue = queue::fake();

    for name in ["large.tif", "read me?.txt", "empty.tif", "missing.tif"] {
        import(&app, &owner, name).await.assert_unprocessable();
    }
    assert_eq!(Dataset::query().count().await?, 0);
    queue.assert_nothing_pushed();
    zenodo.assert_not_sent(|request| request.url().contains("/files/"));

    Ok(())
}

#[laravel::test]
async fn trouble_with_zenodo_is_explained(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let mut restricted = usual();
    restricted["metadata"]["access_right"] = json!("restricted");
    let mut odd = usual();
    odd["files"][0]["checksum"] = json!("none");
    let answers = [
        (client::response().status(404), "no public record"),
        (client::response().status(410), "removed"),
        (client::response().status(403), "not public"),
        (client::response().json(restricted), "not public"),
        (client::response().status(429), "busy"),
        (client::response().status(503), "busy"),
        (client::response().json(odd), "checksum"),
        (client::response().body("<html>"), "could not be read"),
        (
            client::response()
                .status(302)
                .header("location", "http://169.254.169.254/latest"),
            "another address",
        ),
        (
            client::response()
                .status(302)
                .header("location", "https://zenodo.org:444/api/records/1"),
            "another address",
        ),
        // It leads to itself for ever.
        (
            client::response()
                .status(302)
                .header("location", "/api/records/7254221"),
            "another address",
        ),
    ];

    for (answer, reason) in answers {
        app.travel(1.minutes());
        let zenodo = client::fake()
            .with("https://zenodo.org/api/records/7254221", answer)
            .prevent_stray_requests();
        let page = app.get(format!("{PAGE}?record=7254221")).acting_as(&person).await;
        let shown = page.assert_inertia();
        let error = shown.page().props["error"].as_str().unwrap_or_default().to_owned();
        assert!(error.contains(reason), "{reason}: {error}");
        import(&app, &person, "heights.tif").await.assert_unprocessable();
        zenodo.assert_not_sent(|request| !request.url().starts_with("https://zenodo.org/"));
    }
    assert_eq!(Dataset::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_redirect_within_zenodo_is_followed(app: Application) -> laravel::Result<()> {
    // The number of all versions together leads to the newest one.
    let _zenodo = client::fake()
        .with(
            "https://zenodo.org/api/records/7254220",
            client::response()
                .status(302)
                .header("location", "https://zenodo.org/api/records/7254221"),
        )
        .with("https://zenodo.org/api/records/7254221", usual())
        .prevent_stray_requests();

    app.get(format!("{PAGE}?record=10.5281/zenodo.7254220"))
        .acting_as(&user().await?)
        .await
        .assert_inertia()
        .equals("record.id", ID);

    Ok(())
}

#[laravel::test]
async fn a_damaged_or_longer_file_ends_the_import_and_leaves_nothing(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut damaged = README.to_vec();
    damaged[0] = b'h';
    let longer = [README, b"more"].concat();

    for (sent, reason) in [(damaged, "checksum"), (longer, "larger")] {
        let zenodo = client::fake()
            .with("*/files/heights.tif/content", client::response().body(TIFF))
            .with("*/files/read%20me%3F.txt/content", client::response().body(sent))
            .with("https://zenodo.org/api/records/7254221", usual())
            .prevent_stray_requests();
        let version = {
            let _queue = queue::fake();
            import(&app, &owner, "heights.tif").await.assert_redirect();
            DatasetVersion::query()
                .order_by(DatasetVersion::created_at.desc())
                .first_or_fail()
                .await?
        };
        let attachment = Attachment::query()
            .filter(Attachment::version_id.eq(version.id))
            .first_or_fail()
            .await?;

        let mail = mail::fake();
        // Runs at once, and tells of the failure through its error.
        let _ = ImportZenodo { version_id: version.id }.dispatch().await;

        let failed = fresh(&version).await?;
        assert_eq!(failed.status, Status::Failed);
        let told = failed.failure_reason.unwrap_or_default();
        assert!(told.contains(reason) && told.contains("read me?.txt"), "{told}");
        let emails = mail.sent::<FileFailedEmail>();
        assert_eq!((emails.len(), emails[0].mailable().is_import), (1, true));
        assert_nothing_stored(&app, &[&version.original_key, &attachment.key]).await?;

        // A worker that had lost its job may still store a file. The clean-up finds it.
        let files = app.resolve::<LargeFiles>().await;
        files.store_file(&attachment.key, Path::new("Cargo.toml")).await?;
        assert_eq!(remove_leftovers(&files).await?, 0);
        app.travel(2.hours());
        assert_eq!(remove_leftovers(&files).await?, 1);
        assert_nothing_stored(&app, &[&version.original_key, &attachment.key]).await?;
        assert!(Attachment::find(attachment.id).await?.is_none());
        assert_eq!(remove_leftovers(&files).await?, 0);
        app.get(format!("/datasets/{}", version.dataset_id))
            .acting_as(&owner)
            .await
            .assert_inertia()
            .equals("uploads.latest.is_import", true)
            .equals("uploads.latest.status", "failed");
        drop(zenodo);
        app.travel(1.minutes());
    }

    Ok(())
}

/// Others read the reason too, and the API, so it must not follow whoever started the import.
#[laravel::test(app = app_with_queue)]
async fn the_reason_of_a_failed_import_stays_english(app: Application) -> laravel::Result<()> {
    let mut owner = user().await?;
    update!(owner {
        locale: Some("de".to_owned())
    })
    .await?;
    let _zenodo = client::fake()
        .with("*/content", client::response().status(410))
        .with("https://zenodo.org/api/records/7254221", usual());
    import(&app, &owner, "heights.tif").await.assert_redirect();
    let version = DatasetVersion::query().first_or_fail().await?;

    run(&app).await;

    let failed = fresh(&version).await?;
    assert_eq!(failed.status, Status::Failed);
    assert_eq!(
        failed.failure_reason.as_deref(),
        Some("This record was removed from Zenodo.")
    );

    Ok(())
}

#[laravel::test(app = app_with_queue)]
async fn a_busy_zenodo_is_asked_again_later(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let zenodo_down = client::fake()
        .with("*/content", client::response().status(503))
        .with("https://zenodo.org/api/records/7254221", usual());
    import(&app, &owner, "heights.tif").await.assert_redirect();
    let version = DatasetVersion::query().first_or_fail().await?;

    run(&app).await;
    assert_eq!(fresh(&version).await?.status, Status::Importing);
    drop(zenodo_down);

    let _zenodo = zenodo(usual());
    app.travel(2.minutes());
    run(&app).await;
    assert_eq!(fresh(&version).await?.status, Status::Converting);
    assert_eq!(Dataset::query().count().await?, 1);

    Ok(())
}

/// More than one part, in which every 8 bytes hold their own position.
fn two_parts() -> Vec<u8> {
    (0..(PART_SIZE + 1024) / 8).flat_map(u64::to_le_bytes).collect()
}

#[laravel::test]
async fn an_import_continues_after_the_last_whole_part(app: Application) -> laravel::Result<()> {
    let bytes = two_parts();
    let files = app.resolve::<LargeFiles>().await;
    let owner = user().await?;

    // A server may send the rest that was asked for, or everything once more.
    for takes_ranges in [true, false] {
        let content = bytes.clone();
        let zenodo = client::fake()
            .with("*/files/heights.tif/content", move |request: &Request| {
                let range = format!("bytes={PART_SIZE}-");
                assert!(request.has_header("range", &range), "{:?}", request.header("range"));
                if takes_ranges {
                    client::response()
                        .status(206)
                        .body(content[PART_SIZE as usize..].to_vec())
                } else {
                    client::response().body(content.clone())
                }
            })
            .with(
                "https://zenodo.org/api/records/7254221",
                record(json!([file("heights.tif", &bytes)])),
            )
            .prevent_stray_requests();
        let version = {
            let _queue = queue::fake();
            import(&app, &owner, "heights.tif").await.assert_redirect();
            DatasetVersion::query()
                .order_by(DatasetVersion::created_at.desc())
                .first_or_fail()
                .await?
        };
        // What a worker that was stopped leaves behind.
        let upload = files.start(&version.original_key).await?;
        let part = bytes[..PART_SIZE as usize].to_vec();
        assert!(
            files
                .store_part(&version.original_key, &upload, 1, PART_SIZE, Body::from(part))
                .await?
        );

        let queue = queue::fake();
        app.job(ImportZenodo { version_id: version.id })
            .await
            .assert_succeeded();
        queue.assert_pushed::<ConvertVersion>();
        assert_eq!(fresh(&version).await?.status, Status::Converting);
        assert_eq!(files.size(&version.original_key).await?, Some(bytes.len() as u64));
        support::delete_original(&version).await?;
        drop(zenodo);
        app.travel(1.minutes());
    }
    assert_eq!(Dataset::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn an_import_that_only_lacks_the_last_step_asks_for_no_more_bytes(app: Application) -> laravel::Result<()> {
    let zenodo = zenodo(record(json!([file("heights.tif", TIFF)])));
    let version = waiting(&app, &user().await?, "heights.tif").await?;
    let files = app.resolve::<LargeFiles>().await;
    let (key, size) = (&version.original_key, TIFF.len() as u64);
    let upload = files.start(key).await?;
    assert!(files.store_part(key, &upload, 1, size, Body::from(TIFF)).await?);

    let _queue = queue::fake();
    app.job(ImportZenodo { version_id: version.id })
        .await
        .assert_succeeded();
    assert_eq!(fresh(&version).await?.status, Status::Converting);
    assert_eq!(files.size(key).await?, Some(size));
    zenodo.assert_not_sent(|request| request.url().contains("/files/"));

    Ok(())
}

#[laravel::test]
async fn nobody_uploads_a_file_that_is_imported(app: Application) -> laravel::Result<()> {
    let _zenodo = zenodo(usual());
    let owner = user().await?;
    let version = waiting(&app, &owner, "heights.tif").await?;

    let version_url = format!("/versions/{}", version.id);
    for request in [
        app.get(format!("{version_url}/parts")),
        app.put(format!("{version_url}/parts/1")).body("part"),
        app.post(format!("{version_url}/complete")),
        app.delete(format!("{version_url}/upload")),
    ] {
        let answer = request.header("accept", "application/json").acting_as(&owner).await;
        answer.assert_status(409);
        assert_eq!(answer.json()["message"], "This file is being imported.");
    }
    assert_eq!(fresh(&version).await?.status, Status::Importing);

    Ok(())
}

#[laravel::test]
async fn a_job_that_comes_too_late_changes_nothing(app: Application) -> laravel::Result<()> {
    let _zenodo = zenodo(usual());
    let version = waiting(&app, &user().await?, "heights.tif").await?;
    let id = version.id;
    db::query!("UPDATE dataset_versions SET status = 'failed' WHERE id = {id}")
        .update()
        .await?;

    app.job(ImportZenodo { version_id: id }).await.assert_succeeded();
    assert_eq!(fresh(&version).await?.status, Status::Failed);
    assert_nothing_stored(&app, &[&version.original_key]).await
}

#[laravel::test(app = app_with_queue)]
async fn the_next_import_follows_when_one_has_ended(app: Application) -> laravel::Result<()> {
    let _zenodo = zenodo(usual());
    let owner = user().await?;
    for _ in 0..4 {
        import(&app, &owner, "heights.tif").await.assert_redirect();
    }
    // One of them cannot be imported.
    let first = DatasetVersion::query().first_or_fail().await?.id;
    db::query!("UPDATE zenodo_imports SET checksum = 'md5:0' WHERE version_id = {first}")
        .update()
        .await?;
    let jobs = || async {
        db::query!("SELECT count(*) FROM jobs WHERE queue = 'imports'")
            .scalar::<i64>()
            .await
    };
    assert_eq!(jobs().await?, Some(2));

    run(&app).await;
    assert_eq!(jobs().await?, Some(0));
    let ended = DatasetVersion::query().get().await?;
    let failed = ended.iter().filter(|version| version.status == Status::Failed).count();
    let imported = ended
        .iter()
        .filter(|version| version.status == Status::Converting)
        .count();
    assert_eq!((failed, imported), (1, 3));

    Ok(())
}

#[laravel::test(app = app_with_queue)]
async fn the_clean_up_finds_lost_imports(app: Application) -> laravel::Result<()> {
    let _zenodo = zenodo(usual());
    import(&app, &user().await?, "heights.tif").await.assert_redirect();
    let version = DatasetVersion::query().first_or_fail().await?;
    db::query!("DELETE FROM jobs").delete().await?;

    app.travel(1.hours());
    assert_eq!(app::services::imports::send_again().await?, 1);
    assert_eq!(app::services::imports::send_again().await?, 0);
    run(&app).await;
    assert_eq!(fresh(&version).await?.status, Status::Converting);

    Ok(())
}

#[laravel::test]
async fn an_attachment_follows_its_version(app: Application) -> laravel::Result<()> {
    let _zenodo = zenodo(usual());
    let people = people().await?;
    let version = {
        let _queue = queue::fake();
        import(&app, &people.owner, "heights.tif").await.assert_redirect();
        let version = DatasetVersion::query().first_or_fail().await?;
        app.job(ImportZenodo { version_id: version.id })
            .await
            .assert_succeeded();
        version
    };
    let dataset = Dataset::find_or_fail(version.dataset_id).await?;
    grant(&dataset, &people.colleague, None).await?;
    let attachment = Attachment::query().first_or_fail().await?;
    let url = format!("/attachments/{}/download", attachment.id);

    app.get(&url).acting_as(&people.owner).await.assert_status(409);
    let id = version.id;
    db::query!("UPDATE dataset_versions SET status = 'ready', released_at = now() WHERE id = {id}")
        .update()
        .await?;

    let whole = app.get(&url).acting_as(&people.colleague).await;
    whole.assert_ok().assert_download("read me?.txt");
    assert_eq!(whole.bytes().as_ref(), README);
    let rest = app
        .get(&url)
        .header("range", "bytes=8-")
        .acting_as(&people.colleague)
        .await;
    rest.assert_status(206);
    assert_eq!(rest.bytes().as_ref(), &README[8..]);
    let log = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
    let logged: Vec<_> = log
        .iter()
        .map(|entry| (entry.user_id, entry.attachment_id, entry.bytes_from))
        .collect();
    let (person, file) = (people.colleague.id, Some(attachment.id));
    assert_eq!(logged, [(Some(person), file, Some(0)), (Some(person), file, Some(8))]);

    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&people.colleague)
        .await
        .assert_inertia()
        .equals("file.attachments.0.name", "read me?.txt")
        .equals("file.attachments.0.id", attachment.id.to_string());

    let missing = laravel::str::uuid7().to_string();
    for (who, person) in &people.refused {
        let mut answers = Vec::new();
        for id in [&attachment.id.to_string(), &missing] {
            let mut request = app.get(format!("/attachments/{id}/download"));
            if let Some(person) = person {
                request = request.acting_as(person);
            }
            let response = request.await;
            assert_eq!(response.status(), 404, "{who}");
            answers.push(comparable(&response, id));
        }
        assert_eq!(answers[0], answers[1], "{who}");
    }

    Ok(())
}
