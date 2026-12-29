//! What the page of a map gets to draw its layers. Who gets which layer is in `presentation_access.rs`.
mod support;

use app::models::{PresentationKind, ProjectAccess, RampName, Style};
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::presentations::{draft_by, publish_in, vector_of};
use support::raster::{elevation, raster_version};
use support::{dataset_of, in_days, project_of, user, version_of};

/// The maps of the versions on the page, by their ids.
async fn maps_of(app: &Application, address: &str, person: Option<&app::models::User>) -> Value {
    let request = app.get(address);
    let response = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };

    response
        .assert_ok()
        .assert_inertia()
        .prop("maps")
        .cloned()
        .expect("the maps")
}

#[laravel::test]
async fn a_reader_gets_a_map_for_each_layer_that_they_may_open(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let mut open = dataset_of(&author).await?;
    update!(open {
        public_from: in_days(-1)
    })
    .await?;
    let open = vector_of(&open).await?;
    let hidden = vector_of(&dataset_of(&author).await?).await?;
    let content = json!({ "title": "Rain", "layers": [
        { "id": "a", "version_id": open.id },
        { "id": "b", "version_id": hidden.id },
    ] });
    let mut made = draft_by(&author, PresentationKind::Map, &content).await?;
    publish_in(&mut made, &project_of(&author, ProjectAccess::Public).await?).await?;
    let address = format!("/presentations/{}", made.id);

    let guest = maps_of(&app, &address, None).await;
    let ids: Vec<_> = guest.as_object().expect("by version").keys().cloned().collect();
    assert_eq!(ids, [open.id.to_string()]);
    let map = &guest[open.id.to_string()];
    assert_eq!(map["kind"], "vector");
    assert_eq!(map["version_id"], json!(open.id));
    assert_eq!(map["bounds"], json!([-25.0, 34.0, 45.0, 72.0]));
    assert_eq!(map["layers"][0]["name"], "places");

    let own = maps_of(&app, &address, Some(&author)).await;
    assert_eq!(own.as_object().expect("by version").len(), 2);

    Ok(())
}

/// The page shows a layer in the colours of the presentation, and else in those of the dataset.
#[laravel::test]
async fn the_map_of_a_raster_holds_the_colours_of_its_dataset(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&author).await?, &file).await?;
    let content = json!({ "title": "Height", "layers": [{ "id": "a", "version_id": version.id }] });
    let mut made = draft_by(&author, PresentationKind::Map, &content).await?;
    publish_in(&mut made, &project_of(&author, ProjectAccess::Public).await?).await?;
    let saved = Style::Ramp {
        min: 200.0,
        max: 300.0,
        ramp: RampName::Magma,
        hidden: None,
    };
    app::services::styles::save(
        &app::policies::Visitor::in_browser(Some(author.clone())),
        &version,
        &saved,
        author.id,
    )
    .await?;

    let maps = maps_of(&app, &format!("/presentations/{}", made.id), Some(&author)).await;
    let map = &maps[version.id.to_string()];
    assert_eq!(map["kind"], "raster");
    assert_eq!(map["style"]["ramp"], "magma");
    assert!(map["range"].is_object());

    Ok(())
}

/// A version without the facts that a map needs cannot be drawn, and the page still opens.
#[laravel::test]
async fn a_version_without_facts_has_no_map(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let version = version_of(&dataset_of(&author).await?).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id }] });
    let mut made = draft_by(&author, PresentationKind::Map, &content).await?;
    publish_in(&mut made, &project_of(&author, ProjectAccess::Public).await?).await?;

    let maps = maps_of(&app, &format!("/presentations/{}", made.id), Some(&author)).await;
    assert_eq!(maps, json!({}));

    Ok(())
}
