//! The map of a public dataset on another website: what it answers, to whom, and what a browser is told.
mod support;

use std::num::NonZeroU32;

use app::models::{AccessLog, Action, AgreedAccess, DatasetVersion};
use app::settings;
use laravel::feature;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::levels::open;
use support::raster::{LATITUDE, LONGITUDE, ZOOM, elevation, raster_version};
use support::{People, comparable, people, tile_at};

fn tile(prefix: &str, version: &DatasetVersion) -> String {
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    format!("{prefix}/versions/{}/raster/{ZOOM}/{x}/{y}", version.id)
}

async fn a_raster(app: &Application) -> laravel::Result<(People, DatasetVersion)> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(app, &people.dataset, &file).await?;

    Ok((people, version))
}

/// Every address under `/embed` for this dataset.
fn addresses(people: &People, version: &DatasetVersion) -> [String; 3] {
    [
        format!("/embed/datasets/{}", people.dataset.id),
        tile("/embed", version),
        format!("/embed/versions/{}/values/{LONGITUDE}/{LATITUDE}", version.id),
    ]
}

/// Other websites may frame it, and it leaves nothing in the browser.
fn assert_for_other_websites(response: &TestResponse, url: &str) {
    assert_eq!(
        response.header("content-security-policy"),
        Some("frame-ancestors *"),
        "{url}"
    );
    assert!(response.header("set-cookie").is_none(), "{url}");
}

#[laravel::test]
async fn a_public_dataset_is_shown_in_a_frame_without_a_cookie(app: Application) -> laravel::Result<()> {
    let (people, version) = a_raster(&app).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;

    for url in addresses(&people, &version) {
        let response = app.get(&url).await;
        response.assert_ok();
        assert_for_other_websites(&response, &url);
    }
    let page = app.get(format!("/embed/datasets/{}", people.dataset.id)).await;
    page.assert_see(&version.id.to_string());
    assert!(page.header("set-cookie").is_none());

    let log = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
    assert!(log.iter().all(|line| line.user_id.is_none()), "as a guest");
    assert!(log.iter().any(|line| line.action == Action::Open));

    Ok(())
}

#[laravel::test]
async fn a_dataset_that_is_not_public_is_not_found_also_by_its_owner(app: Application) -> laravel::Result<()> {
    let (people, version) = a_raster(&app).await?;
    let owner = people.named("owner");
    let missing = format!("/embed/datasets/{}", Uuid::new_v4());
    let nothing = comparable(&app.get(&missing).await, &missing);

    for url in addresses(&people, &version) {
        for person in [None, Some(owner)] {
            let request = app.get(&url);
            let response = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            response.assert_not_found();
            assert_for_other_websites(&response, &url);
            if url.contains("/datasets/") {
                assert_eq!(comparable(&response, &url), nothing, "{url}");
            }
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_withdrawn_file_is_said_to_be_so(app: Application) -> laravel::Result<()> {
    let (people, mut version) = a_raster(&app).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    update!(version {
        withdrawn_at: Some(laravel::now()),
        withdrawn_reason: Some("Wrong".to_owned())
    })
    .await?;

    let page = app.get(format!("/embed/datasets/{}", people.dataset.id)).await;
    page.assert_ok().assert_see("&quot;withdrawn&quot;:true");
    app.get(tile("/embed", &version)).await.assert_status(410);

    Ok(())
}

#[laravel::test]
async fn the_language_is_the_institutes_or_the_one_named(app: Application) -> laravel::Result<()> {
    let (people, _version) = a_raster(&app).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let url = format!("/embed/datasets/{}", people.dataset.id);

    app.get(&url).await.assert_see(r#"<html lang="en">"#);
    app.get(format!("{url}?lang=de"))
        .await
        .assert_see(r#"<html lang="de">"#);
    // The cookie of the website itself is not looked at.
    app.get(&url)
        .cookie("language", "de")
        .await
        .assert_see(r#"<html lang="en">"#);

    Ok(())
}

#[laravel::test]
async fn frame_tiles_count_for_the_limit_of_guests(app: Application) -> laravel::Result<()> {
    let (people, version) = a_raster(&app).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    feature::activate_with(settings::guest_tiles, NonZeroU32::new(1).expect("one")).await?;

    app.get(tile("/embed", &version)).await.assert_ok();
    // One count with the tiles of the pages.
    app.get(tile("", &version)).await.assert_status(429);

    Ok(())
}

#[laravel::test]
async fn every_other_page_still_forbids_frames(app: Application) -> laravel::Result<()> {
    let (people, _version) = a_raster(&app).await?;
    let mut tried = 0;

    for route in app.routes().iter() {
        let uri = route.uri.trim_start_matches('/');
        if !route.methods.iter().any(|method| method == "GET" || method == "ANY") || uri.starts_with("embed/") {
            continue;
        }
        let address = uri
            .split('/')
            .map(|part| {
                if part.starts_with('{') {
                    people.dataset.id.to_string()
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        let response = app.get(format!("/{address}")).await;
        assert_eq!(response.header("x-frame-options"), Some("SAMEORIGIN"), "{uri}");
        assert!(
            !response
                .header("content-security-policy")
                .is_some_and(|policy| policy.contains("frame-ancestors *")),
            "{uri}"
        );
        tried += 1;
    }
    assert!(tried > 40);

    Ok(())
}
