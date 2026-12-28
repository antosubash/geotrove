//! What guests get of a public dataset, and what is left when it is no longer public.
mod support;

use std::num::NonZeroU32;
use std::path::Path;

use app::models::{AccessLog, Action, AgreedAccess, Attachment, Dataset, DatasetVersion, ProjectAccess, User};
use app::services::deletions;
use app::settings;
use laravel::feature;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use support::levels::open;
use support::raster::{LATITUDE, LONGITUDE, ZOOM, elevation, raster_version};
use support::{People, comparable, people, tile_at, version_with, ways_to_ask};

const ORIGINAL: &str = "../tests/data/elevation-float32.tif";

fn as_person(request: TestRequest, person: Option<&User>) -> TestRequest {
    match person {
        Some(person) => request.acting_as(person),
        None => request,
    }
}

fn tile(version: &DatasetVersion) -> String {
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    format!("/versions/{}/raster/{ZOOM}/{x}/{y}", version.id)
}

async fn public_raster(app: &Application) -> laravel::Result<(People, DatasetVersion)> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(app, &people.dataset, &file).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;

    Ok((people, version))
}

#[laravel::test]
async fn guests_open_everything_of_a_public_dataset(app: Application) -> laravel::Result<()> {
    let (people, version) = public_raster(&app).await?;
    let attachment = create!(Attachment {
        version_id: version.id,
        name: "legend.txt",
        size_bytes: version.size_bytes,
        checksum: "",
        key: version.original_key.clone(),
    })
    .await?;
    let original = std::fs::read(ORIGINAL)?;

    for (who, person) in [
        ("guest", None),
        ("unverified account", Some(people.named("unverified account"))),
    ] {
        let page = as_person(app.get(format!("/datasets/{}", people.dataset.id)), person).await;
        page.assert_ok()
            .assert_inertia()
            .equals("is_owner", false)
            .equals("file.id", version.id.to_string())
            .equals("map.version_id", version.id.to_string())
            .equals("grants", json!([]))
            .equals("invitations", json!([]))
            .equals("latest", json!(null));
        as_person(app.get(tile(&version)), person).await.assert_ok();
        for url in [
            format!("/versions/{}/download", version.id),
            format!("/attachments/{}/download", attachment.id),
        ] {
            let download = as_person(app.get(&url), person).await;
            download.assert_ok();
            assert!(*download.bytes() == original, "{who} {url}");
        }
    }

    // An unconfirmed address may be someone else's, so the log does not name the account.
    let log = AccessLog::query()
        .filter(AccessLog::action.eq(Action::Download))
        .order_by(AccessLog::id.asc())
        .get()
        .await?;
    let seen: Vec<_> = log
        .iter()
        .map(|row| (row.user_id, row.dataset_id, row.attachment_id))
        .collect();
    let rows = [None, Some(attachment.id)].map(|file| (None, people.dataset.id, file));
    assert_eq!(seen, [rows, rows].concat());

    Ok(())
}

#[laravel::test]
async fn closing_a_dataset_counts_from_the_next_request_on(app: Application) -> laravel::Result<()> {
    let (people, version) = public_raster(&app).await?;
    let shown = app.get(tile(&version)).await;
    shown.assert_ok();
    let etag = shown.headers()["etag"].to_str().unwrap().to_owned();
    let urls = [
        format!("/datasets/{}", people.dataset.id),
        tile(&version),
        format!("/versions/{}/download", version.id),
    ];
    let ask = async |known: bool| -> Vec<u16> {
        let mut seen = Vec::new();
        for url in &urls {
            let request = app.get(url);
            let request = if known {
                request.header("if-none-match", &etag)
            } else {
                request
            };
            seen.push(request.await.status().as_u16());
        }
        seen
    };

    assert_eq!(ask(false).await, [200, 200, 200]);
    assert_eq!(ask(true).await[1], 304);
    open(&people, Some(AgreedAccess::Shared), None).await?;
    assert_eq!(ask(false).await, [404, 404, 404], "the owner agrees to less");
    assert_eq!(ask(true).await, [404, 404, 404], "the owner agrees to less");
    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Public)).await?;
    assert_eq!(ask(false).await, [200, 200, 200]);
    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Private)).await?;
    assert_eq!(ask(true).await, [404, 404, 404], "the project becomes private");

    Ok(())
}

#[laravel::test]
async fn a_running_download_of_a_guest_checks_access_again(app: Application) -> laravel::Result<()> {
    let _app = app;
    let people = people().await?;
    let version = support::version_of(&people.dataset).await?;
    let guest = app::policies::Visitor::in_browser(None);

    open(&people, Some(AgreedAccess::Public), None).await?;
    assert!(DatasetVersion::still_served(&guest, version.id).await.is_ok());
    open(&people, None, None).await?;
    assert!(DatasetVersion::still_served(&guest, version.id).await.is_err());

    Ok(())
}

#[laravel::test]
async fn a_running_download_ends_with_the_staff_date(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = support::version_of(&people.dataset).await?;
    let staff = app::policies::Visitor::in_browser(Some(people.named("staff").clone()));

    open(&people, Some(AgreedAccess::Internal), None).await?;
    assert!(DatasetVersion::still_served(&staff, version.id).await.is_ok());
    app.travel(1.days());
    assert!(DatasetVersion::still_served(&staff, version.id).await.is_err());

    Ok(())
}

#[laravel::test]
async fn a_shared_link_names_only_what_guests_can_open(app: Application) -> laravel::Result<()> {
    let mut people = people().await?;
    let mut version = support::version_of(&people.dataset).await?;
    let dataset = &mut people.dataset;
    update!(dataset {
        title: "Forests of <b>Styria</b>",
        description: format!("Tree cover\nin \"2020\". {}", "More. ".repeat(100)),
    })
    .await?;
    let url = format!("/datasets/{}", people.dataset.id);
    let default = app.get("/login").await;
    let default = tag(&default, "og:description");
    // The owner can open the page also when guests cannot.
    let shown = async || app.get(&url).acting_as(&people.owner).await;

    let closed = shown().await;
    closed.assert_ok();
    assert_eq!(tag(&closed, "og:title"), laravel::config().app.name);
    assert_eq!(tag(&closed, "og:description"), default);

    open(&people, Some(AgreedAccess::Public), None).await?;
    let numbered = format!("{url}/versions/{}", version.number);
    for page in [shown().await, app.get(&url).await, app.get(&numbered).await] {
        page.assert_ok();
        assert!(
            tag(&page, "og:title").contains("Forests of &lt;b&gt;Styria"),
            "{}",
            tag(&page, "og:title")
        );
        let description = tag(&page, "og:description");
        assert!(
            description.starts_with("Tree cover in &quot;2020&quot;. More."),
            "{description}"
        );
        assert!(description.len() < 250, "{description}");
    }

    // It counts from the next request on.
    for lower in [AgreedAccess::Internal, AgreedAccess::Shared] {
        open(&people, Some(lower), None).await?;
        let closed = shown().await;
        closed.assert_ok();
        assert_eq!(tag(&closed, "og:title"), laravel::config().app.name);
        assert_eq!(tag(&closed, "og:description"), default);
    }
    open(&people, Some(AgreedAccess::Public), None).await?;

    update!(version {
        withdrawn_at: Some(laravel::now()),
        withdrawn_reason: Some("Wrong"),
    })
    .await?;
    let withdrawn = app.get(&url).await;
    withdrawn.assert_ok();
    assert_eq!(tag(&withdrawn, "og:title"), laravel::config().app.name);
    assert_eq!(tag(&withdrawn, "og:description"), default);

    Ok(())
}

/// The content of a tag for shared links, as it stands in the page.
fn tag(page: &TestResponse, name: &str) -> String {
    let page = page.text();
    let (_, rest) = page
        .split_once(&format!("property=\"{name}\" content=\""))
        .unwrap_or_else(|| panic!("no {name}: {page}"));
    rest.split_once('"').expect("an end").0.to_owned()
}

fn per_minute(limit: u32) -> NonZeroU32 {
    NonZeroU32::new(limit).unwrap()
}

/// `limit` requests are answered, and the next one is refused.
async fn assert_limited(app: &Application, limit: usize, hidden: &str, missing: &str) {
    let ways = ways_to_ask(app).await;
    for _ in 0..limit {
        app.get(hidden).await.assert_not_found();
    }
    let mut answers: Vec<TestResponse> = Vec::new();
    for url in [hidden, missing] {
        let mut request = app.get(url);
        for (name, value) in &ways[0] {
            request = request.header(name, value);
        }
        answers.push(request.await);
    }
    assert_eq!(answers[0].status(), 429, "{hidden}");
    assert_eq!(
        comparable(&answers[0], hidden),
        comparable(&answers[1], missing),
        "a limit must not tell a hidden version from a missing one"
    );
}

#[laravel::test]
async fn guests_have_a_limit_that_can_change_while_the_system_runs(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_with(&app, &people.dataset, "a.tif", Path::new(ORIGINAL)).await?;
    let missing = laravel::str::uuid7();
    feature::activate_with(settings::guest_downloads, per_minute(2)).await?;
    feature::activate_with(settings::guest_tiles, per_minute(3)).await?;

    let download = |id| format!("/versions/{id}/download");
    assert_limited(&app, 2, &download(version.id), &download(missing)).await;
    let tile = |id| format!("/versions/{id}/vector/0/0/0");
    assert_limited(&app, 3, &tile(version.id), &tile(missing)).await;

    // Making accounts that nobody confirms must not raise it.
    app.get(download(missing))
        .acting_as(people.named("unverified account"))
        .await
        .assert_status(429);
    // People with an account do not share the limit of whoever else is on their network.
    for _ in 0..4 {
        app.get(download(version.id))
            .acting_as(&people.colleague)
            .await
            .assert_ok();
    }

    feature::activate_with(settings::guest_downloads, per_minute(9)).await?;
    app.travel(1.minutes());
    for _ in 0..5 {
        app.get(download(version.id)).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn a_public_dataset_can_be_deleted_and_its_project_stays(app: Application) -> laravel::Result<()> {
    let _queue = laravel::queue::fake();
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Public)).await?;
    // A project cannot disappear under a dataset, which would then count as one without a project.
    assert!(people.project.clone().delete().await.is_err());

    deletions::delete(&people.dataset).await?;
    app.get(format!("/datasets/{}", people.dataset.id))
        .await
        .assert_not_found();
    assert!(
        !Dataset::query()
            .filter(Dataset::project_id.eq(people.project.id))
            .exists()
            .await?
    );

    Ok(())
}
