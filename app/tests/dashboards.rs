//! What a dashboard offers its author, and what its readers get of its tiles.
mod support;

use app::models::{Kind, PresentationKind, ProjectAccess, User};
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::presentations::{draft_by, publish_in, vector_of};
use support::table::table_version;
use support::{dataset_of, project_of, user};

/// A vector file with a title.
async fn titled(owner: &User, title: &str) -> laravel::Result<app::models::DatasetVersion> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        title: title.to_owned()
    })
    .await?;

    vector_of(&dataset).await
}

#[laravel::test]
async fn a_chart_is_offered_only_files_with_rows(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    titled(&author, "Cities").await?;
    let mut raster = titled(&author, "Heights").await?;
    update!(raster { kind: Kind::Raster }).await?;
    titled(&user().await?, "Closed").await?;
    let mut flat = dataset_of(&author).await?;
    update!(flat {
        title: "Flat".to_owned()
    })
    .await?;
    table_version(&app, &flat).await?;
    let made = draft_by(&author, PresentationKind::Dashboard, &json!({ "title": "Rain" })).await?;

    let page = app
        .get(format!("/presentations/{}/edit", made.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia();
    page.missing("table_choices");
    let asked = page.reload_only(&["table_choices"]).await;
    let choices: Value = asked.prop("table_choices").cloned().expect("the choices");

    let mut titles: Vec<_> = choices
        .as_array()
        .expect("a list")
        .iter()
        .map(|one| one["title"].as_str().expect("a title"))
        .collect();
    titles.sort_unstable();
    assert_eq!(titles, ["Cities", "Flat"]);

    Ok(())
}

#[laravel::test]
async fn a_tile_that_a_reader_may_not_see_leaves_no_gap(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let author = user().await?;
    let closed = titled(&author, "Closed").await?;
    let chart = |id: &str| json!({ "id": id, "version_id": closed.id, "question": {} });
    let content = json!({ "title": "Rain", "layers": [{ "id": "l", "version_id": closed.id }],
        "view": [9.0, 46.0, 17.0, 49.0], "tiles": [
        { "id": "first", "type": "text", "text": "Before" },
        { "id": "second", "type": "number", "chart": chart("c") },
        { "id": "map", "type": "map" },
        { "id": "blank", "type": "text", "text": " " },
        { "id": "last", "type": "text", "text": "After" },
    ] });
    let project = project_of(&author, ProjectAccess::Public).await?;
    let mut made = draft_by(&author, PresentationKind::Dashboard, &content).await?;
    publish_in(&mut made, &project).await?;

    let page = app
        .get(format!("/presentations/{}", made.id))
        .await
        .assert_ok()
        .assert_inertia();
    let read = page.prop("content").expect("the content");
    let ids: Vec<_> = read["tiles"]
        .as_array()
        .expect("tiles")
        .iter()
        .map(|tile| &tile["id"])
        .collect();
    assert_eq!(ids, ["first", "last"]);
    // The place that the map opened with is that of what is hidden.
    assert_eq!(read["view"], Value::Null);

    Ok(())
}
