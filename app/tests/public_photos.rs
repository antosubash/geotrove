//! The photos that everyone may use, for maps and websites elsewhere: “The public list” in
//! `docs/plans/image-collections.md`.

mod support;

use std::num::NonZeroU32;

use app::models::{
    AgreedAccess, Dataset, DatasetVersion, Image, ImageReport, ImageState, Project, ProjectAccess, Reason, User,
};
use app::services::collections::RESERVED;
use app::services::tokens::Holder;
use app::settings;
use laravel::feature;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use support::assistants::token;
use support::levels::open;
use support::photos::{PLACE, archive_of, cover, photo};
use support::{People, people};

const LIST: &str = "/public/images.geojson";

fn by(request: TestRequest, person: Option<&User>) -> TestRequest {
    match person {
        Some(person) => request.acting_as(person),
        None => request,
    }
}

/// A checked photo of a public collection in a public project.
async fn public_photo(people: &People) -> laravel::Result<Image> {
    let version = archive_of(&people.dataset).await?;
    let mut image = cover(photo(&version, "secret-name.jpg", Some(PLACE)).await?, &json!([])).await?;
    update!(image {
        state: ImageState::Checked
    })
    .await?;
    open(people, Some(AgreedAccess::Public), Some(ProjectAccess::Public)).await?;

    Ok(image)
}

/// The ids in the list.
fn ids(answer: &TestResponse) -> Vec<String> {
    let list: Value = answer.assert_ok().json();
    let features = list["features"].as_array().expect("features");
    assert_eq!(list["numberReturned"], features.len());
    features
        .iter()
        .map(|feature| feature["id"].as_str().expect("an id").to_owned())
        .collect()
}

fn copy(image: &Image, size: &str) -> String {
    format!("/public/images/{}/{size}", image.id)
}

#[laravel::test]
async fn everyone_gets_the_list_and_the_photos_in_it(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = public_photo(&people).await?;

    let answer = app.get(LIST).await;
    answer
        .assert_ok()
        .assert_header("content-type", "application/geo+json")
        .assert_header("cache-control", "no-cache");
    assert!(answer.headers().get("set-cookie").is_none());
    assert!(
        !answer.text().contains("secret-name"),
        "the name of a file is not for others"
    );

    let list: Value = answer.json();
    assert_eq!(list["type"], "FeatureCollection");
    assert_eq!(list["numberMatched"], 1);
    let feature = &list["features"][0];
    assert_eq!(
        feature["geometry"],
        json!({"type": "Point", "coordinates": [PLACE.0, PLACE.1]})
    );
    let about = &feature["properties"];
    assert_eq!(about["licence"], "CC-BY-4.0");
    assert_eq!(about["collection"], people.dataset.title);
    assert_eq!(about["taken_at"], "2024-05-31T14:03:09");
    assert_eq!(about["credit"], people.owner.name);
    let page = format!("/datasets/{}", people.dataset.id);
    assert!(about["page"].as_str().is_some_and(|address| address.ends_with(&page)));

    for size in ["small", "medium", "full"] {
        // Whole addresses, because the list is read on other websites.
        let address = about[size].as_str().expect("an address");
        assert!(address.starts_with("http"), "{address}");
        assert!(address.ends_with(&copy(&image, size)), "{address}");
        let answer = app.get(copy(&image, size)).await;
        answer
            .assert_ok()
            .assert_header("content-type", "image/jpeg")
            .assert_header("cache-control", "no-cache");
        assert_eq!(answer.text(), format!("{size}.jpg"));
    }
    app.get(copy(&image, "original")).await.assert_not_found();

    let mut dataset = Dataset::find_or_fail(people.dataset.id).await?;
    update!(dataset {
        authors: "Example, Ada\n Example, Ben "
    })
    .await?;
    let credit = async || app.get(LIST).await.json()["features"][0]["properties"]["credit"].clone();
    assert_eq!(credit().await, "Example, Ada; Example, Ben");
    // Beside each of thousands of photos, a long list would make the answer huge.
    update!(dataset { authors: "A\nB\nC\nD" }).await?;
    assert_eq!(credit().await, "A; B; C; et al.");
    Ok(())
}

/// One photo for each condition, each of which fails only that one.
#[laravel::test]
async fn what_fails_one_condition_is_missing(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let good = public_photo(&people).await?;
    let version = DatasetVersion::find_or_fail(good.version_id).await?;
    let checked = async |name: &str| -> laravel::Result<Image> {
        let mut image = cover(photo(&version, name, Some(PLACE)).await?, &json!([])).await?;
        update!(image {
            state: ImageState::Checked
        })
        .await?;
        Ok(image)
    };
    let waiting = photo(&version, "waiting.jpg", Some(PLACE)).await?;
    let unchecked = cover(photo(&version, "unchecked.jpg", Some(PLACE)).await?, &json!([])).await?;
    let mut failed = checked("failed.jpg").await?;
    update!(failed {
        state: ImageState::Failed
    })
    .await?;
    let mut withheld = checked("withheld.jpg").await?;
    update!(withheld {
        withheld_at: laravel::now()
    })
    .await?;
    let mut reserved = checked("reserved.jpg").await?;
    update!(reserved { licence: RESERVED }).await?;
    let mut unlicensed = checked("unlicensed.jpg").await?;
    update!(unlicensed {
        licence: None::<String>
    })
    .await?;

    let reported = checked("reported.jpg").await?;
    create!(ImageReport {
        dataset_id: people.dataset.id,
        image_id: reported.id,
        reason: Reason::Private,
        hides: true,
    })
    .await?;
    // Not on a map, but everyone may see it.
    let mut unplaced = cover(photo(&version, "unplaced.jpg", None).await?, &json!([])).await?;
    update!(unplaced {
        state: ImageState::Checked
    })
    .await?;
    app.get(copy(&unplaced, "small")).await.assert_ok();

    // The owner is signed in, and still gets what a guest gets.
    for person in [None, Some(&people.owner), Some(people.named("administrator"))] {
        assert_eq!(ids(&by(app.get(LIST), person).await), [good.id.to_string()]);
        for (name, image) in [
            ("waiting", &waiting),
            ("unchecked", &unchecked),
            ("failed", &failed),
            ("withheld", &withheld),
            ("reserved", &reserved),
            ("unlicensed", &unlicensed),
            ("reported", &reported),
        ] {
            let status = by(app.get(copy(image, "small")), person).await.status().as_u16();
            assert_eq!(status, 404, "{name}");
        }
    }

    // A collection can be public without a project.
    open(&people, Some(AgreedAccess::Public), None).await?;
    assert_eq!(ids(&app.get(LIST).await), [good.id.to_string()]);

    // Neither does a token help.
    let secret = token(&people.owner, Holder::Script).await?;
    assert_eq!(
        ids(&app.get(LIST).token(secret.plain_text()).await),
        [good.id.to_string()]
    );

    for (agreed, access) in [
        (None, Some(ProjectAccess::Public)),
        (Some(AgreedAccess::Shared), Some(ProjectAccess::Public)),
        (Some(AgreedAccess::Internal), Some(ProjectAccess::Public)),
        (Some(AgreedAccess::Public), Some(ProjectAccess::Private)),
        (Some(AgreedAccess::Public), Some(ProjectAccess::Shared)),
        (Some(AgreedAccess::Public), Some(ProjectAccess::Internal)),
    ] {
        open(&people, agreed, access).await?;
        for person in [None, Some(&people.owner)] {
            assert!(
                ids(&by(app.get(LIST), person).await).is_empty(),
                "{agreed:?}, {access:?}"
            );
            by(app.get(copy(&good, "small")), person).await.assert_not_found();
        }
    }
    Ok(())
}

/// What a map kept from before does not help either.
#[laravel::test]
async fn a_photo_that_is_withheld_is_gone_from_the_next_request_on(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut image = public_photo(&people).await?;
    let tag = |answer: &TestResponse| answer.headers()["etag"].to_str().expect("a tag").to_owned();
    let list = tag(&app.get(LIST).await);
    let small = tag(&app.get(copy(&image, "small")).await);
    let again = async |address: String, tag: &str| {
        let answer = app.get(address).header("if-none-match", tag).await;
        answer.status().as_u16()
    };
    assert_eq!(again(LIST.to_owned(), &list).await, 304);
    assert_eq!(again(copy(&image, "small"), &small).await, 304);

    update!(image {
        withheld_at: laravel::now()
    })
    .await?;
    assert_eq!(again(LIST.to_owned(), &list).await, 200);
    assert!(ids(&app.get(LIST).await).is_empty());
    assert_eq!(again(copy(&image, "small"), &small).await, 404);
    Ok(())
}

#[laravel::test]
async fn the_list_of_one_project_says_nothing_of_hidden_ones(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = public_photo(&people).await?;
    let of = async |project: String| app.get(format!("{LIST}?project={project}")).await;
    assert_eq!(ids(&of(people.project.id.to_string()).await), [image.id.to_string()]);

    let missing = of(laravel::str::uuid7().to_string()).await;
    assert!(ids(&missing).is_empty());
    for wrong in ["nonsense", ""] {
        assert_eq!(of(wrong.to_owned()).await.text(), missing.text(), "{wrong}");
    }

    let mut project = Project::find_or_fail(people.project.id).await?;
    update!(project {
        access: ProjectAccess::Private
    })
    .await?;
    let hidden = of(people.project.id.to_string()).await;
    assert_eq!(hidden.text(), missing.text());
    Ok(())
}

#[laravel::test]
async fn the_page_of_a_project_names_the_list_only_if_it_holds_photos(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut image = public_photo(&people).await?;
    let page = format!("/projects/{}", people.project.id);
    let address = async || -> Value {
        let answer = app.get(&page).header("x-inertia", "true").await;
        answer.assert_ok().json()["props"]["photos_address"].clone()
    };
    let shown = address().await;
    let query = format!("{LIST}?project={}", people.project.id);
    assert!(shown.as_str().is_some_and(|shown| shown.ends_with(&query)), "{shown}");

    update!(image {
        withheld_at: laravel::now()
    })
    .await?;
    assert_eq!(address().await, Value::Null);
    Ok(())
}

/// A website elsewhere may read these addresses, but no page of the app, and never with a cookie.
#[laravel::test]
async fn another_website_reads_only_the_public_addresses(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = public_photo(&people).await?;
    let from_elsewhere = async |address: String| app.get(address).header("origin", "https://map.example").await;

    for address in [LIST.to_owned(), copy(&image, "small")] {
        let answer = from_elsewhere(address).await;
        answer.assert_ok().assert_header("access-control-allow-origin", "*");
        assert!(answer.headers().get("access-control-allow-credentials").is_none());
    }
    for address in [
        "/catalog".to_owned(),
        format!("/datasets/{}/images.geojson", people.dataset.id),
        format!("/images/{}/small", image.id),
    ] {
        let answer = from_elsewhere(address.clone()).await;
        answer.assert_ok();
        assert!(
            answer.headers().get("access-control-allow-origin").is_none(),
            "{address}"
        );
    }
    Ok(())
}

/// Signed in or not: these addresses do not look at who asks.
#[laravel::test]
async fn one_network_has_a_limit(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = public_photo(&people).await?;
    let two = NonZeroU32::new(2).expect("two");
    feature::activate_with(settings::guest_tiles, two).await?;
    feature::activate_with(settings::guest_downloads, two).await?;
    // The list counts as a download and its photos as tiles.
    for address in [LIST.to_owned(), copy(&image, "small")] {
        for expected in [200, 200, 429] {
            let answer = app.get(&address).acting_as(&people.owner).await;
            assert_eq!(answer.status().as_u16(), expected, "{address}");
        }
    }
    Ok(())
}
