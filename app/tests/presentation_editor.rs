//! What the page of a draft gets to build a map: what it draws, and the datasets that its author can add.
mod support;

use app::models::{Kind, PresentationKind};
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::presentations::{draft_by, noted, save, vector_of};
use support::raster::{elevation, raster_version};
use support::{dataset_of, grant, in_days, user};

/// A dataset with a title, and a version that can be drawn.
async fn titled(
    owner: &app::models::User,
    title: &str,
) -> laravel::Result<(app::models::Dataset, app::models::DatasetVersion)> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        title: title.to_owned()
    })
    .await?;
    let version = vector_of(&dataset).await?;

    Ok((dataset, version))
}

/// The titles that the page offers to add, after it asked for them.
async fn offered(app: &Application, address: &str, person: &app::models::User) -> Vec<String> {
    let page = app.get(address).acting_as(person).await.assert_ok().assert_inertia();
    page.missing("choices");
    let asked = page.reload_only(&["choices"]).await;
    let choices: Value = asked.prop("choices").cloned().expect("the choices");

    choices
        .as_array()
        .expect("a list")
        .iter()
        .map(|choice| choice["title"].as_str().expect("a title").to_owned())
        .collect()
}

#[laravel::test]
async fn the_page_of_a_draft_holds_what_its_map_draws(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let (_, own) = titled(&author, "Own").await?;
    let (_, closed) = titled(&user().await?, "Closed").await?;
    let content = json!({ "title": "Rain", "layers": [
        { "id": "a", "version_id": own.id },
        { "id": "b", "version_id": closed.id },
    ] });
    let made = draft_by(&author, PresentationKind::Map, &content).await?;

    let page = app
        .get(format!("/presentations/{}/edit", made.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia();
    let maps = page.prop("maps").expect("the maps");
    let ids: Vec<_> = maps.as_object().expect("by version").keys().cloned().collect();
    assert_eq!(ids, [own.id.to_string()]);

    Ok(())
}

#[laravel::test]
async fn an_author_is_offered_only_what_they_can_open_and_draw(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let other = user().await?;
    titled(&author, "Own rain").await?;
    let (mut public, _) = titled(&other, "Public harvests").await?;
    update!(public {
        public_from: in_days(-1)
    })
    .await?;
    let (shared, _) = titled(&other, "Shared soils").await?;
    grant(&shared, &author, None).await?;
    titled(&other, "Secret").await?;
    let (mut findable, _) = titled(&other, "Findable only").await?;
    update!(findable { on_request: true }).await?;
    let (_, mut photos) = titled(&author, "Photos").await?;
    update!(photos { kind: Kind::Images }).await?;
    let (_, mut withdrawn) = titled(&author, "Withdrawn").await?;
    update!(withdrawn {
        withdrawn_at: in_days(-1)
    })
    .await?;
    dataset_of(&author).await?;
    let made = draft_by(&author, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    let address = format!("/presentations/{}/edit", made.id);

    let mut all = offered(&app, &address, &author).await;
    all.sort();
    assert_eq!(all, ["Own rain", "Public harvests", "Shared soils"]);

    let searched = offered(&app, &format!("{address}?q=harvests"), &author).await;
    assert_eq!(searched, ["Public harvests"]);

    Ok(())
}

/// Each choice says which version a layer would show: the newest that everyone who has the dataset gets.
#[laravel::test]
async fn a_choice_holds_the_newest_released_version(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let (dataset, _) = titled(&author, "Rain").await?;
    let mut second = vector_of(&dataset).await?;
    update!(second { number: 2 }).await?;
    let mut third = vector_of(&dataset).await?;
    update!(third {
        number: 3,
        released_at: None
    })
    .await?;
    let made = draft_by(&author, PresentationKind::Map, &json!({ "title": "Rain" })).await?;

    let page = app
        .get(format!("/presentations/{}/edit", made.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .reload_only(&["choices"])
        .await;
    let choices = page.prop("choices").expect("the choices");
    assert_eq!(choices.as_array().map(Vec::len), Some(1));
    assert_eq!(choices[0]["version_id"], json!(second.id));
    assert_eq!(choices[0]["number"], 2);
    assert_eq!(choices[0]["title"], "Rain");

    Ok(())
}

#[laravel::test]
async fn colours_on_a_map_change_nothing_of_the_dataset(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let (_dir, file) = elevation();
    let dataset = dataset_of(&author).await?;
    let version = raster_version(&app, &dataset, &file).await?;
    let made = draft_by(&author, PresentationKind::Map, &json!({ "title": "Height" })).await?;
    let style = json!({ "type": "ramp", "min": 200.0, "max": 300.0, "ramp": "magma" });
    let content = json!({ "title": "Height", "layers": [{ "id": "a", "version_id": version.id, "style": style }] });
    save(&app, &made, &author, 0, &content).await.assert_ok();

    let page = app
        .get(format!("/presentations/{}/edit", made.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(
        page.prop("content").expect("the draft")["layers"][0]["style"]["ramp"],
        "magma"
    );
    assert_eq!(
        page.prop("maps").expect("the maps")[version.id.to_string()]["style"],
        Value::Null
    );
    let of_dataset = app
        .get(format!("/datasets/{}", dataset.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia();
    let file = of_dataset.prop("file").expect("its file");
    assert_eq!(file["map"]["style"], Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_dataset_page_starts_a_map_with_its_newest_version(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let (dataset, _) = titled(&author, "Rain").await?;
    let newest = vector_of(&dataset).await?;
    let can_map = async |person: &app::models::User| {
        let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(person).await;
        page.assert_ok().assert_inertia().prop("viewer").expect("the viewer")["can_map"].clone()
    };
    assert_eq!(can_map(&author).await, true);

    let form = json!({ "kind": "map", "title": "Rain", "dataset": dataset.id });
    let started = app.post("/presentations").acting_as(&author).json(&form).await;

    let made = app::models::Presentation::query().first().await?.expect("a map");
    // The host is that of the setting `APP_URL`, which differs between machines.
    let location = started.assert_redirect().header("location").expect("an address");
    assert!(
        location.ends_with(&format!("/presentations/{}/edit", made.id)),
        "{location}"
    );
    assert_eq!(made.draft["layers"][0]["version_id"], json!(newest.id));
    // Found again when the version is deleted.
    assert_eq!(noted(&made).await?.first().map(|row| row.0), Some(newest.id));

    let stranger = user().await?;
    // As for a dataset that does not exist.
    let hidden = app.post("/presentations").acting_as(&stranger).json(&form).await;
    let none = json!({ "kind": "map", "title": "Rain", "dataset": laravel::str::Uuid::nil() });
    let missing = app.post("/presentations").acting_as(&stranger).json(&none).await;
    assert_eq!(hidden.assert_not_found().text(), missing.assert_not_found().text());
    assert_eq!(app::models::Presentation::query().count().await?, 1);

    Ok(())
}
