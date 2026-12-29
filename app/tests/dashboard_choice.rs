//! The choice of a dashboard: one list of values, which narrows the charts for whoever picks one.
//! `presentation_access.rs` and `presentation_review_parts.rs` try that it shows nothing to who may not open its datasets.
mod support;

use app::models::{ChartAnswer, Dataset, DatasetVersion, Presentation, PresentationKind, ProjectAccess, User};
use app::policies::Visitor;
use app::services::presentations;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::presentations::{draft_by, now, publish_in, save};
use support::{dataset_of, grant, project_of, user, vector};

/// Two datasets with the same cities, both private, each with a chart. The list comes from the first.
struct Case {
    author: User,
    cities: DatasetVersion,
    others: DatasetVersion,
    made: Presentation,
}

fn chart_tile(name: &str, version: &DatasetVersion) -> Value {
    json!({ "id": format!("tile-{name}"), "type": "bars", "chart": {
        "id": name, "version_id": version.id,
        "question": { "group_by": ["name"], "in_order": true, "limit": 500 },
    } })
}

fn content(cities: &DatasetVersion, others: &DatasetVersion) -> Value {
    json!({ "title": "Cities", "tiles": [chart_tile("first", cities), chart_tile("second", others)], "choice": {
        "id": "choice", "title": "Country", "values": ["Austria", "France", "Nowhere "], "version_id": cities.id,
        "columns": [{ "version_id": cities.id, "layer": 1, "column": "country" }],
    } })
}

async fn version_of_cities(app: &Application, author: &User) -> laravel::Result<DatasetVersion> {
    let dataset = dataset_of(author).await?;
    let (_dir, file) = vector::cities();
    let mut version = vector::vector_version(app, &dataset, &file).await?;
    let mut facts = version.meta.clone().expect("a ready version has facts");
    facts["layers"][0]["fields"] = json!([{ "name": "country", "type": "string" }]);
    facts["layers"][0]["source"]["columns"] =
        json!([{ "name": "country", "type": "String" }, { "name": "people", "type": "Integer64" }]);
    update!(version { meta: facts }).await?;

    Ok(version)
}

async fn case(app: &Application) -> laravel::Result<Case> {
    let author = user().await?;
    let cities = version_of_cities(app, &author).await?;
    let others = version_of_cities(app, &author).await?;
    let project = project_of(&author, ProjectAccess::Public).await?;
    let content = content(&cities, &others);
    let mut made = draft_by(&author, PresentationKind::Dashboard, &content).await?;
    publish_in(&mut made, &project).await?;

    Ok(Case {
        author,
        cities,
        others,
        made,
    })
}

async fn reader_of(versions: &[&DatasetVersion]) -> laravel::Result<User> {
    let reader = user().await?;
    for version in versions {
        let dataset = Dataset::find_or_fail(version.dataset_id).await?;
        grant(&dataset, &reader, None).await?;
    }

    Ok(reader)
}

async fn chart(
    app: &Application,
    made: &Presentation,
    chart: &str,
    query: &str,
    reader: &User,
) -> laravel::testing::TestResponse {
    app.get(format!("/presentations/{}/charts/{chart}{query}", made.id))
        .header("accept", "application/json")
        .acting_as(reader)
        .await
}

/// What the file answers to the question of the charts with this country only.
async fn filtered(app: &Application, version: &DatasetVersion, country: &str, author: &User) -> Value {
    app.post(format!("/versions/{}/summary", version.id))
        .json(json!({
            "group_by": ["name"], "in_order": true, "limit": 500,
            "filters": [{ "column": "country", "is": "equal", "value": country }],
        }))
        .acting_as(author)
        .await
        .assert_ok()
        .json()
}

#[laravel::test]
async fn a_choice_narrows_the_charts_that_have_its_column(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = reader_of(&[&it.cities, &it.others]).await?;

    let all = chart(&app, &it.made, "first", "", &reader).await.assert_ok().json();
    let chosen = chart(&app, &it.made, "first", "?choice=France", &reader)
        .await
        .assert_ok()
        .json();
    assert_eq!(chosen, filtered(&app, &it.cities, "France", &it.author).await);
    assert_ne!(chosen, all);

    // This chart has no column for the choice.
    let other = chart(&app, &it.made, "second", "", &reader).await.assert_ok().json();
    let narrowed = chart(&app, &it.made, "second", "?choice=France", &reader)
        .await
        .assert_ok()
        .json();
    assert_eq!(narrowed, other);

    Ok(())
}

/// Laravel trims what it reads from an address, and a value matches only as it is written.
#[laravel::test]
async fn a_value_keeps_its_spaces(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = reader_of(&[&it.cities]).await?;

    for query in ["?choice=Nowhere%20", "?choice=Nowhere+"] {
        let answer = chart(&app, &it.made, "first", query, &reader).await.assert_ok().json();
        assert_eq!(answer["group_count"], 0, "{query}");
    }
    chart(&app, &it.made, "first", "?choice=Nowhere", &reader)
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn a_value_that_is_not_in_the_list_asks_no_question(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = reader_of(&[&it.cities, &it.others]).await?;

    for name in ["first", "second"] {
        chart(&app, &it.made, name, "?choice=Spain", &reader)
            .await
            .assert_status(422);
        chart(&app, &it.made, name, "?choice=", &reader)
            .await
            .assert_status(422);
    }
    assert_eq!(ChartAnswer::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn whoever_may_not_open_the_source_gets_neither_the_list_nor_a_value(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = reader_of(&[&it.others]).await?;

    let visitor = Visitor::in_browser(Some(reader.clone()));
    let shown = presentations::shown_to(&visitor, &now(&it.made).await?)
        .await?
        .expect("something is left");
    let shown = serde_json::to_string(&shown)?;
    assert!(!shown.contains("Austria") && !shown.contains("choice"), "{shown}");

    // A value of the list and one that is not in it answer the same.
    let known = chart(&app, &it.made, "second", "?choice=Austria", &reader).await;
    let unknown = chart(&app, &it.made, "second", "?choice=Spain", &reader).await;
    assert_eq!((known.status(), known.text()), (unknown.status(), unknown.text()));
    assert_eq!(known.status(), 422);
    assert_eq!(ChartAnswer::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_choice_is_checked_when_it_is_saved(app: Application) -> laravel::Result<()> {
    let author = user().await?;
    let cities = version_of_cities(&app, &author).await?;
    let others = version_of_cities(&app, &author).await?;
    let made = draft_by(&author, PresentationKind::Dashboard, &json!({ "title": "Cities" })).await?;
    let good = content(&cities, &others);

    let change = |change: fn(&mut Value)| {
        let mut content = good.clone();
        change(&mut content);
        content
    };
    for (content, place) in [
        (
            change(|content| content["choice"]["values"] = json!([])),
            "content.choice.values",
        ),
        (
            change(|content| content["choice"]["values"] = json!(["a", "a"])),
            "content.choice.values",
        ),
        (
            change(|content| content["choice"]["values"] = json!((0..21).map(|n| n.to_string()).collect::<Vec<_>>())),
            "content.choice.values",
        ),
        (
            change(|content| content["choice"]["columns"][0]["column"] = json!("people")),
            "content.choice.columns.0",
        ),
        (
            change(|content| content["choice"]["columns"][0]["column"] = json!("gone")),
            "content.choice.columns.0",
        ),
        (
            change(|content| content["choice"]["columns"][0]["layer"] = json!(2)),
            "content.choice.columns.0",
        ),
        (
            change(|content| {
                let column = content["choice"]["columns"][0].clone();
                content["choice"]["columns"]
                    .as_array_mut()
                    .expect("a list")
                    .push(column);
            }),
            "content.choice.columns.1",
        ),
        (
            change(|content| {
                content["tiles"].as_array_mut().expect("a list").remove(0);
            }),
            "content.choice.columns.0",
        ),
    ] {
        let refused = save(&app, &made, &author, 0, &content).await;
        refused.assert_status(422);
        assert!(
            refused.json()["errors"].get(place).is_some(),
            "{place}: {}",
            refused.text()
        );
    }

    let saved = save(&app, &made, &author, 0, &good).await.assert_ok().json();
    assert_ne!(
        saved["content"]["choice"]["id"], "choice",
        "the server names each new part"
    );

    let map = draft_by(&author, PresentationKind::Map, &json!({ "title": "Cities" })).await?;
    let mut on_a_map = good.clone();
    on_a_map["tiles"] = json!([]);
    on_a_map["choice"]["columns"] = json!([]);
    save(&app, &map, &author, 0, &on_a_map).await.assert_status(422);

    Ok(())
}

/// Someone else's dataset gives neither a list nor a column, and an unchanged choice is not checked again.
#[laravel::test]
async fn a_new_choice_needs_the_dataset_to_be_open(app: Application) -> laravel::Result<()> {
    let author = user().await?;
    let cities = version_of_cities(&app, &author).await?;
    let others = version_of_cities(&app, &author).await?;
    let stranger = user().await?;
    let made = draft_by(&stranger, PresentationKind::Dashboard, &json!({ "title": "Cities" })).await?;
    let content = json!({ "title": "Cities", "choice": {
        "id": "choice", "values": ["Austria"], "version_id": cities.id,
    } });
    let refused = save(&app, &made, &stranger, 0, &content).await;
    refused.assert_status(422);
    assert!(
        refused.json()["errors"].get("content.choice.version_id").is_some(),
        "{}",
        refused.text()
    );

    let kept = json!({ "title": "Cities", "tiles": [chart_tile("first", &others)], "choice": {
        "id": "choice", "values": ["Austria"], "version_id": cities.id,
        "columns": [{ "version_id": others.id, "layer": 1, "column": "country" }],
    } });
    let made = draft_by(&stranger, PresentationKind::Dashboard, &kept).await?;
    let mut renamed = kept.clone();
    renamed["title"] = json!("Towns");
    save(&app, &made, &stranger, 0, &renamed).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_dataset_that_is_gone_takes_its_list_along(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    presentations::forget_restored(vec![it.cities.id]).await?;

    let made = now(&it.made).await?;
    for content in [Some(made.draft_content()?), made.published_content()?] {
        let content = content.expect("published");
        assert!(content.choice.is_none());
        assert_eq!(content.tiles.len(), 1);
    }
    // So does one that is only the source of the list.
    let made = draft_by(
        &it.author,
        PresentationKind::Dashboard,
        &json!({ "title": "Cities", "choice": { "id": "choice", "values": ["Austria"], "version_id": it.others.id } }),
    )
    .await?;
    presentations::forget_restored(vec![it.others.id]).await?;
    assert!(now(&made).await?.draft_content()?.choice.is_none());

    Ok(())
}
