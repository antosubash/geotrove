//! How the owner of a collection checks its photos and withholds single ones.

mod support;

use app::jobs::CoverPhotos;
use app::models::{AccessLog, Action, Dataset, Deed, Details, Image, ImageState, User};
use laravel::db;
use laravel::model::update;
use laravel::queue;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::photos::{PLACE, archive_of, covered_photo, photo};
use support::{assert_hidden, dataset_of, people, user, ways_to_ask};

async fn page(app: &Application, owner: &User, dataset: &Dataset, query: &str) -> TestResponse {
    let [.., open_page] = ways_to_ask(app).await;
    let request = app
        .get(format!("/datasets/{}/check{query}", dataset.id))
        .acting_as(owner);
    open_page
        .into_iter()
        .fold(request, |request, (name, value)| request.header(name, value))
        .await
}

async fn props(app: &Application, owner: &User, dataset: &Dataset, query: &str) -> Value {
    let page = page(app, owner, dataset, query).await;
    assert_eq!(page.json()["component"], "datasets/check");
    page.json()["props"].clone()
}

fn names(props: &Value) -> Vec<&str> {
    let photos = props["photos"].as_array().unwrap();
    photos.iter().map(|photo| photo["name"].as_str().unwrap()).collect()
}

fn doubt(reason: &str) -> Value {
    json!({"edges": [0.1, 0.1, 0.2, 0.2], "reason": reason})
}

async fn check(app: &Application, owner: &User, image: &Image, run: Option<Uuid>) -> TestResponse {
    app.post(format!("/images/{}/check", image.id))
        .acting_as(owner)
        .json(json!({ "run": run }))
        .await
}

async fn checked_by(image: &Image) -> laravel::Result<(Option<i64>, bool)> {
    let run_id = image.current_run_id;
    let run = db::query!("SELECT checked_by, checked_at IS NOT NULL AS has_time FROM image_runs WHERE id = {run_id}")
        .select_one()
        .await?
        .unwrap();
    Ok((run.try_get("checked_by")?, run.try_get("has_time")?))
}

#[laravel::test]
async fn the_most_doubtful_photos_come_first(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    covered_photo(&version, "b.jpg", &json!([])).await?;
    covered_photo(&version, "a.jpg", &json!([])).await?;
    covered_photo(
        &version,
        "crowd.jpg",
        &json!([doubt("small_face"), doubt("small_face"), doubt("low_score")]),
    )
    .await?;
    let uncovered = covered_photo(&version, "wall.jpg", &json!([doubt("too_large")])).await?;
    photo(&version, "waits.jpg", Some(PLACE)).await?;

    let first = props(&app, &owner, &dataset, "").await;
    // What the program left uncovered comes before what it covered with doubt.
    assert_eq!(names(&first), ["wall.jpg", "crowd.jpg", "a.jpg", "b.jpg"]);
    assert_eq!(first["show"], "open");
    assert_eq!(
        first["counts"],
        json!({"open": 4, "checked": 0, "withheld": 0, "waiting": 1})
    );
    assert_eq!(
        first["photos"][0],
        json!({
            "id": uncovered.id, "run": uncovered.current_run_id, "name": "wall.jpg", "state": "cleaned",
            "withheld": false, "taken_at": "2024-05-31T14:03:09",
            "unsure": [{"edges": [0.1, 0.1, 0.2, 0.2], "reason": "too_large"}],
        })
    );

    // Those that somebody has stepped over stay at the start of the list.
    let next = props(&app, &owner, &dataset, "?skip=3").await;
    assert_eq!(names(&next), ["b.jpg"]);
    Ok(())
}

#[laravel::test]
async fn a_check_counts_for_the_copy_that_was_looked_at(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let image = covered_photo(&version, "a.jpg", &json!([])).await?;

    // Another copy has replaced the one on the screen.
    let other = check(&app, &owner, &image, Some(laravel::str::uuid7())).await;
    assert_eq!(other.status(), 409);
    check(&app, &owner, &image, None)
        .await
        .assert_unprocessable()
        .assert_invalid(&["run"]);
    assert_eq!(Image::find_or_fail(image.id).await?.state, ImageState::Cleaned);
    assert_eq!(checked_by(&image).await?, (None, false));

    // Twice, because the answer to the first may get lost.
    for _ in 0..2 {
        check(&app, &owner, &image, image.current_run_id)
            .await
            .assert_no_content();
    }
    assert_eq!(Image::find_or_fail(image.id).await?.state, ImageState::Checked);
    assert_eq!(checked_by(&image).await?, (Some(i64::try_from(owner.id)?), true));

    let page = props(&app, &owner, &dataset, "?show=checked").await;
    assert_eq!(names(&page), ["a.jpg"]);
    assert_eq!(
        page["counts"],
        json!({"open": 0, "checked": 1, "withheld": 0, "waiting": 0})
    );
    Ok(())
}

#[laravel::test]
async fn a_photo_that_is_not_covered_cannot_be_checked(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let waiting = photo(&version, "a.jpg", None).await?;
    let mut failed = photo(&version, "b.jpg", None).await?;
    update!(failed {
        state: ImageState::Failed
    })
    .await?;

    for image in [waiting, failed] {
        let answer = check(&app, &owner, &image, image.current_run_id).await;
        assert_eq!(answer.status(), 409);
        assert_eq!(Image::find_or_fail(image.id).await?.state, image.state);
        assert_eq!(checked_by(&image).await?, (None, false));
    }
    Ok(())
}

#[laravel::test]
async fn a_photo_is_withheld_and_shown_again_and_both_are_logged(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let image = covered_photo(&version, "a.jpg", &json!([])).await?;
    let address = format!("/images/{}/withhold", image.id);

    // Twice each: the second one changes and records nothing.
    for _ in 0..2 {
        app.post(&address).acting_as(&owner).await.assert_no_content();
    }
    assert!(Image::find_or_fail(image.id).await?.withheld_at.is_some());
    assert!(names(&props(&app, &owner, &dataset, "").await).is_empty());
    let withheld = props(&app, &owner, &dataset, "?show=withheld").await;
    assert_eq!(names(&withheld), ["a.jpg"]);
    assert_eq!(withheld["photos"][0]["withheld"], true);
    assert_eq!(
        withheld["counts"],
        json!({"open": 0, "checked": 0, "withheld": 1, "waiting": 0})
    );

    for _ in 0..2 {
        app.delete(&address).acting_as(&owner).await.assert_no_content();
    }
    let image = Image::find_or_fail(image.id).await?;
    // It still has to be checked.
    assert_eq!((image.withheld_at, image.state), (None, ImageState::Cleaned));

    let log = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
    let lines: Vec<_> = log
        .iter()
        .map(|line| (line.action, line.user_id, line.image_id, line.details.clone()))
        .collect();
    let by = owner.name_and_address();
    let details = |deed| Some(Details { by: by.clone(), deed });
    let photo = "a.jpg".to_owned();
    assert_eq!(
        lines,
        [
            (
                Action::Withhold,
                Some(owner.id),
                Some(image.id),
                details(Deed::PhotoWithheld { photo: photo.clone() })
            ),
            (
                Action::ShowAgain,
                Some(owner.id),
                Some(image.id),
                details(Deed::PhotoShownAgain { photo })
            ),
        ]
    );
    app.get(format!("/datasets/{}/log", dataset.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("photo_withheld");
    Ok(())
}

#[laravel::test]
async fn only_a_collection_has_a_page_to_check(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    page(&app, &owner, &dataset, "").await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn an_address_with_nonsense_shows_the_photos_to_check(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    covered_photo(&archive_of(&dataset).await?, "a.jpg", &json!([])).await?;
    for query in ["?show=everything", "?skip=-1", "?skip=18446744073709551615&show=open"] {
        page(&app, &owner, &dataset, query).await.assert_ok();
    }
    Ok(())
}

async fn cover(app: &Application, owner: &User, image: &Image, areas: Value) -> TestResponse {
    app.post(format!("/images/{}/areas", image.id))
        .acting_as(owner)
        .json(json!({ "run": image.current_run_id, "areas": areas }))
        .await
}

#[laravel::test]
async fn a_photo_with_a_marked_place_is_no_longer_checked_from_that_moment(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let image = covered_photo(&version, "a.jpg", &json!([])).await?;
    check(&app, &owner, &image, image.current_run_id)
        .await
        .assert_no_content();

    for wrong in [
        json!([]),
        json!([[0.1, 0.1, 0.2]]),
        json!([[0.2, 0.1, 0.1, 0.2]]),
        json!([[0.1, 0.1, 0.2, 1.1]]),
        json!(vec![[0.1, 0.1, 0.2, 0.2]; 101]),
    ] {
        cover(&app, &owner, &image, wrong).await.assert_invalid(&["areas"]);
        assert_eq!(Image::find_or_fail(image.id).await?.state, ImageState::Checked);
    }

    let queue = queue::fake();
    let places = json!([[0.1, 0.1, 0.2, 0.2]]);
    cover(&app, &owner, &image, places.clone()).await.assert_no_content();
    let now = Image::find_or_fail(image.id).await?;
    assert_eq!(
        (now.state, now.cover_areas),
        (ImageState::Waiting, Some(places.clone()))
    );
    queue.assert_pushed::<CoverPhotos>();
    // Neither the old copy nor the same places again.
    assert_eq!(check(&app, &owner, &image, image.current_run_id).await.status(), 409);
    assert_eq!(cover(&app, &owner, &image, places).await.status(), 409);
    Ok(())
}

#[laravel::test]
async fn a_photo_that_failed_can_be_tried_again(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let mut image = photo(&version, "a.jpg", None).await?;
    let marked = json!([[0.1, 0.1, 0.2, 0.2]]);
    update!(image {
        state: ImageState::Failed,
        failure_reason: "It takes too long",
        cover_tries: 8,
        cover_areas: marked.clone()
    })
    .await?;
    let queue = queue::fake();
    cover(&app, &owner, &image, json!([])).await.assert_no_content();
    queue.assert_pushed::<CoverPhotos>();
    let now = Image::find_or_fail(image.id).await?;
    assert_eq!(
        (now.state, now.cover_tries, now.failure_reason, now.cover_areas),
        (ImageState::Waiting, 0, None, Some(marked))
    );
    Ok(())
}

#[laravel::test]
async fn nobody_else_checks_or_withholds(app: Application) -> laravel::Result<()> {
    let mut people = people().await?;
    let version = archive_of(&people.dataset).await?;
    let image = covered_photo(&version, "a.jpg", &json!([])).await?;
    // Sharing a collection opens nothing yet.
    people.refused.push(("colleague", Some(people.colleague.clone())));
    for (name, person) in &people.refused {
        for (method, action) in [
            ("POST", "check"),
            ("POST", "areas"),
            ("POST", "withhold"),
            ("DELETE", "withhold"),
        ] {
            let request = app
                .request(method.parse()?, format!("/images/{}/{action}", image.id))
                .json(json!({ "run": image.current_run_id }));
            let answer = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            assert_eq!(answer.status(), 404, "{name}: {method} {action}");
        }
    }
    let image = Image::find_or_fail(image.id).await?;
    assert_eq!((image.state, image.withheld_at), (ImageState::Cleaned, None));
    let id = people.dataset.id.to_string();
    assert_hidden(&app, &people, &id, "x", |id| vec![format!("/datasets/{id}/check")]).await;
    Ok(())
}
