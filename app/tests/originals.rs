//! What becomes of the originals of photos once somebody has checked them.

mod support;

use app::http::handlers::datasets;
use app::jobs::TellAboutOriginals;
use app::mail::OriginalsEndEmail;
use app::models::{Dataset, DatasetVersion, Image, ImageState, User};
use app::services::accounts;
use app::settings::{self, MailServer};
use laravel::db;
use laravel::feature;
use laravel::mail::{self, MailFake};
use laravel::model::update;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::photos::{PLACE, archive_of, cover, photo};
use support::{dataset_of, people, user};

/// A photo of 8 bytes with its place, covered and checked now.
async fn checked(app: &Application, owner: &User, version: &DatasetVersion, name: &str) -> laravel::Result<Image> {
    let image = cover(photo(version, name, Some(PLACE)).await?, &json!([])).await?;
    app.post(format!("/images/{}/check", image.id))
        .acting_as(owner)
        .json(json!({ "run": image.current_run_id }))
        .await
        .assert_no_content();

    Image::find_or_fail(image.id).await
}

async fn keep(app: &Application, owner: &User, dataset: &Dataset, keep: bool) -> TestResponse {
    app.patch(format!("/datasets/{}/originals", dataset.id))
        .acting_as(owner)
        .json(json!({ "keep": keep }))
        .await
}

/// Nothing goes in a system that cannot tell anyone. The tests never reach this server.
async fn with_email() -> laravel::Result<MailFake> {
    set_mail_server(Some(json!({
        "host": "mail.example.org", "port": 25, "encryption": "none", "from": "geotrove@example.org",
    })))
    .await?;

    Ok(mail::fake())
}

async fn set_mail_server(server: Option<Value>) -> laravel::Result<()> {
    match server {
        Some(server) => {
            feature::activate_with(settings::mail_server, serde_json::from_value::<MailServer>(server)?).await
        }
        None => feature::deactivate(settings::mail_server).await,
    }
}

async fn clean(app: &Application) {
    app.command("deletions:clean").await.assert_successful();
}

/// Lets time pass as the hourly clean-up sees it, which has to tell the owner a week before.
async fn pass(app: &Application, days: i64) {
    for _ in 0..days {
        app.travel(1.days());
        clean(app).await;
    }
}

async fn status(app: &Application, owner: &User, image: &Image, file: &str) -> u16 {
    let answer = app.get(format!("/images/{}/{file}", image.id)).acting_as(owner).await;

    answer.status().as_u16()
}

async fn counted(version: &DatasetVersion) -> laravel::Result<Option<i64>> {
    Ok(DatasetVersion::find_or_fail(version.id).await?.derived_bytes)
}

async fn is_stored(image: &Image) -> laravel::Result<bool> {
    storage::disk("s3")?
        .exists(&Image::original_key_of(image.version_id, image.id))
        .await
}

#[laravel::test]
async fn an_original_goes_30_days_after_the_check(app: Application) -> laravel::Result<()> {
    let _mail = with_email().await?;
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut version = archive_of(&dataset).await?;
    update!(version { derived_bytes: 100 }).await?;
    let image = checked(&app, &owner, &version, "a.jpg").await?;
    let unchecked = cover(photo(&version, "b.jpg", None).await?, &json!([])).await?;

    pass(&app, 29).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 200);

    pass(&app, 2).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 404);
    assert_eq!(status(&app, &owner, &image, "full").await, 200);
    // A backup that has begun still needs the file. It no longer counts for the owner, also in that backup.
    assert!(is_stored(&image).await?);
    assert_eq!(counted(&version).await?, Some(100 - 8));
    let map = app
        .get(format!("/datasets/{}/images.geojson", dataset.id))
        .acting_as(&owner)
        .await;
    assert_eq!(map.json()["features"][0]["properties"]["original"], false);

    app.travel(25.hours());
    clean(&app).await;
    assert!(!is_stored(&image).await?);
    assert_eq!(status(&app, &owner, &image, "full").await, 200);
    let after = Image::find_or_fail(image.id).await?;
    assert_eq!((after.original_key, after.original_ended_at), (None, None));
    // Once, however often the clean-up runs.
    clean(&app).await;
    assert_eq!(counted(&version).await?, Some(100 - 8));

    assert_eq!(status(&app, &owner, &unchecked, "original").await, 200);
    assert!(is_stored(&unchecked).await?);
    Ok(())
}

#[laravel::test]
async fn the_owner_can_keep_the_originals(app: Application) -> laravel::Result<()> {
    let _mail = with_email().await?;
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let image = checked(&app, &owner, &version, "a.jpg").await?;
    let address = format!("/datasets/{}", dataset.id);
    keep(&app, &owner, &dataset, true).await.assert_redirect_to(&address);
    pass(&app, 60).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 200);

    // The days are over, but the owner is told first.
    keep(&app, &owner, &dataset, false).await.assert_redirect_to(&address);
    pass(&app, 7).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 200);
    pass(&app, 3).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 404);
    Ok(())
}

async fn ending(app: &Application, owner: &User, dataset: &Dataset) -> Value {
    let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(owner).await;
    page.assert_inertia().prop("originals_ending").cloned().unwrap()
}

#[laravel::test]
async fn the_owner_is_told_a_week_before_and_can_still_keep_them(app: Application) -> laravel::Result<()> {
    let mail = with_email().await?;
    let mut owner = user().await?;
    update!(owner { wants_emails: false }).await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let first = checked(&app, &owner, &version, "a.jpg").await?;
    pass(&app, 20).await;
    let second = checked(&app, &owner, &version, "b.jpg").await?;
    pass(&app, 1).await;
    mail.assert_nothing_sent();
    assert_eq!(ending(&app, &owner, &dataset).await, Value::Null);

    pass(&app, 2).await;
    mail.assert_sent_to::<OriginalsEndEmail>(&owner);
    let text = mail.sent::<OriginalsEndEmail>()[0].html().expect("a page").to_owned();
    let page = route!(datasets::show, dataset.id)?;
    assert!(
        text.contains(&dataset.title) && text.contains(&page) && text.contains("2 "),
        "{text}"
    );
    // It was sent today or yesterday.
    let days = [6, 7].map(|days| laravel::now().plus(days.days()).strftime("%-d %B %Y").to_string());
    assert!(days.iter().any(|day| text.contains(day)), "{text}");
    assert_eq!(ending(&app, &owner, &dataset).await["photos"], 2);

    // One email is about both.
    pass(&app, 9).await;
    assert_eq!(status(&app, &owner, &first, "original").await, 404);
    assert_eq!(status(&app, &owner, &second, "original").await, 200);
    pass(&app, 20).await;
    assert_eq!(status(&app, &owner, &second, "original").await, 404);
    mail.assert_sent_times::<OriginalsEndEmail>(1);
    Ok(())
}

#[laravel::test]
async fn nothing_goes_without_a_date_or_without_telling_its_owner(app: Application) -> laravel::Result<()> {
    let mail = with_email().await?;
    let (owner, mut new_owner) = (user().await?, user().await?);
    let mut dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let image = checked(&app, &owner, &version, "a.jpg").await?;
    let undated = checked(&app, &owner, &version, "b.jpg").await?;
    let run_id = undated.current_run_id;
    db::query!("UPDATE image_runs SET checked_at = NULL WHERE id = {run_id}")
        .update()
        .await?;
    pass(&app, 28).await;
    mail.assert_sent_times::<OriginalsEndEmail>(1);

    // Someone else owns the collection now, whose account is disabled at first.
    update!(new_owner {
        disabled_at: laravel::now()
    })
    .await?;
    update!(dataset { owner_id: new_owner.id }).await?;
    pass(&app, 20).await;
    mail.assert_sent_times::<OriginalsEndEmail>(1);
    assert!(Image::find_or_fail(image.id).await?.original_key.is_some());
    update!(new_owner { disabled_at: None }).await?;
    pass(&app, 6).await;
    mail.assert_sent_to::<OriginalsEndEmail>(&new_owner);
    assert!(Image::find_or_fail(image.id).await?.original_key.is_some());
    pass(&app, 3).await;
    assert!(Image::find_or_fail(image.id).await?.original_key.is_none());
    assert!(Image::find_or_fail(undated.id).await?.original_key.is_some());
    Ok(())
}

/// An email that only reaches a log tells nobody, and neither does one that no server takes.
#[laravel::test]
async fn nothing_goes_while_no_email_can_be_sent(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let image = checked(&app, &owner, &archive_of(&dataset).await?, "a.jpg").await?;
    let is_told = async || -> laravel::Result<bool> {
        Ok(Dataset::find_or_fail(dataset.id)
            .await?
            .originals_announced_at
            .is_some())
    };
    pass(&app, 60).await;
    assert!(!is_told().await?);

    // Nobody listens there.
    let closed = json!({ "host": "127.0.0.1", "port": 1, "encryption": "none", "from": "geotrove@example.org" });
    set_mail_server(Some(closed)).await?;
    let sent = TellAboutOriginals { dataset_id: dataset.id }.dispatch_sync().await;
    assert!(sent.is_err() && !is_told().await?);
    set_mail_server(None).await?;
    pass(&app, 20).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 200);

    let mail = with_email().await?;
    pass(&app, 7).await;
    mail.assert_sent_times::<OriginalsEndEmail>(1);
    assert_eq!(status(&app, &owner, &image, "original").await, 200);
    pass(&app, 3).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 404);
    Ok(())
}

#[laravel::test]
async fn whoever_could_not_answer_is_told_again(app: Application) -> laravel::Result<()> {
    let mail = with_email().await?;
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let image = checked(&app, &owner, &version, "a.jpg").await?;
    pass(&app, 24).await;
    mail.assert_sent_times::<OriginalsEndEmail>(1);

    accounts::disable(&owner).await?;
    pass(&app, 20).await;
    assert!(Image::find_or_fail(image.id).await?.original_key.is_some());
    accounts::enable(&owner).await?;
    pass(&app, 7).await;
    mail.assert_sent_times::<OriginalsEndEmail>(2);
    assert!(Image::find_or_fail(image.id).await?.original_key.is_some());
    pass(&app, 3).await;
    assert!(Image::find_or_fail(image.id).await?.original_key.is_none());
    Ok(())
}

/// Whoever covers a photo again has not finished with it.
#[laravel::test]
async fn a_photo_that_is_no_longer_checked_keeps_its_original(app: Application) -> laravel::Result<()> {
    let _mail = with_email().await?;
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    for state in [ImageState::Waiting, ImageState::Cleaned, ImageState::Failed] {
        let mut image = checked(&app, &owner, &version, &format!("{state:?}.jpg")).await?;
        update!(image { state: state }).await?;
    }
    pass(&app, 60).await;
    let kept = Image::query().filter(Image::original_key.is_not_null()).count().await?;
    assert_eq!(kept, 3);
    Ok(())
}

#[laravel::test]
async fn only_the_owner_of_a_collection_decides_about_originals(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    // This is no collection yet.
    keep(&app, &people.owner, &people.dataset, true)
        .await
        .assert_not_found();
    archive_of(&people.dataset).await?;
    keep(&app, &people.colleague, &people.dataset, true)
        .await
        .assert_not_found();
    assert!(!Dataset::find_or_fail(people.dataset.id).await?.keep_originals);
    app.patch(format!("/datasets/{}/originals", people.dataset.id))
        .acting_as(&people.owner)
        .json(json!({}))
        .await
        .assert_unprocessable();
    Ok(())
}

/// The copies of a photo have the names of their files in them, 8 bytes or more each.
#[laravel::test]
async fn an_original_that_ended_is_not_taken_off_again_with_its_photo(app: Application) -> laravel::Result<()> {
    let _mail = with_email().await?;
    let owner = user().await?;
    let mut version = archive_of(&dataset_of(&owner).await?).await?;
    update!(version { derived_bytes: 100 }).await?;
    let image = checked(&app, &owner, &version, "a.jpg").await?;
    pass(&app, 31).await;
    app.delete(format!("/images/{}", image.id))
        .acting_as(&owner)
        .await
        .assert_no_content();
    let copies = "small.jpg".len() + "medium.jpg".len() + "full.jpg".len();
    assert_eq!(counted(&version).await?, Some(100 - 8 - i64::try_from(copies)?));
    assert!(!is_stored(&image).await?);
    Ok(())
}

#[laravel::test]
async fn covering_a_photo_again_starts_the_days_anew(app: Application) -> laravel::Result<()> {
    let mail = with_email().await?;
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let mut image = checked(&app, &owner, &version, "a.jpg").await?;
    // The owner has been told about the first check.
    pass(&app, 24).await;
    mail.assert_sent_times::<OriginalsEndEmail>(1);
    // What covering leaves: a new run, which somebody then checks.
    let (id, run_id) = (image.id, laravel::str::uuid7());
    db::query!(
        "INSERT INTO image_runs (id, image_id, models, areas, unsure, created_at) VALUES ({run_id}, {id}, '[]', '[]', '[]', now())"
    )
    .insert()
    .await?;
    update!(image {
        state: ImageState::Cleaned,
        current_run_id: run_id
    })
    .await?;
    app.post(format!("/images/{id}/check"))
        .acting_as(&owner)
        .json(json!({ "run": run_id }))
        .await
        .assert_no_content();

    pass(&app, 24).await;
    mail.assert_sent_times::<OriginalsEndEmail>(2);
    pass(&app, 5).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 200);
    pass(&app, 2).await;
    assert_eq!(status(&app, &owner, &image, "original").await, 404);
    Ok(())
}
