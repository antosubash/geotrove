//! A table has no places. Every list and address knows it, and none treats it as a map.
mod support;

use app::models::{Dataset, DatasetVersion, PresentationKind, User};
use app::services::openness;
use app::services::tokens::Holder;
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::assistants::token;
use support::mcp::call;
use support::presentations::{draft_by, save};
use support::table::table_version;
use support::{dataset_of, user};

async fn table_of(app: &Application, owner: &User) -> laravel::Result<(Dataset, DatasetVersion)> {
    let dataset = dataset_of(owner).await?;
    let version = table_version(app, &dataset).await?;

    Ok((dataset, version))
}

async fn get(app: &Application, person: &User, address: &str) -> laravel::testing::TestResponse {
    app.get(address).acting_as(person).await
}

#[laravel::test]
async fn a_table_is_in_the_catalog_but_not_on_its_map(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = table_of(&app, &ada).await?;

    for query in ["", "?kind=table"] {
        let page = get(&app, &ada, &format!("/catalog{query}")).await.assert_inertia();
        let listed = &page.prop("results.data").expect("results")[0];
        assert_eq!(listed["id"], json!(dataset.id), "{query}");
        assert_eq!(listed["kind"], "table");
        assert_eq!(listed["picture"], Value::Null);
    }
    let outlines = get(&app, &ada, "/catalog/outlines").await.json();
    assert_eq!(outlines["features"], json!([]));
    // A search by area cannot find what has no place.
    let page = get(&app, &ada, "/catalog?bbox=-180,-90,180,90").await.assert_inertia();
    assert_eq!(page.prop("results.data"), Some(&json!([])));

    Ok(())
}

#[laravel::test]
async fn no_map_service_serves_a_table(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, version) = table_of(&app, &ada).await?;
    let (v, d) = (version.id, dataset.id);

    for address in [
        format!("/versions/{v}/raster/0/0/0"),
        format!("/versions/{v}/vector/0/0/0"),
        format!("/api/datasets/{d}/wmts"),
        format!("/api/datasets/{d}/features"),
        format!("/versions/{v}/style"),
    ] {
        get(&app, &ada, &address).await.assert_status(404);
    }
    get(&app, &ada, &format!("/versions/{v}/picture"))
        .await
        .assert_status(204);
    get(&app, &ada, &format!("/versions/{v}/values/16/48"))
        .await
        .assert_status(422);
    let page = get(&app, &ada, &format!("/datasets/{d}"))
        .await
        .assert_ok()
        .assert_inertia();
    assert_eq!(page.prop("file").expect("a file")["map"], Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_table_has_rows_and_csv_but_no_geojson(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (_, version) = table_of(&app, &ada).await?;
    let v = version.id;

    let rows = get(&app, &ada, &format!("/versions/{v}/rows")).await;
    rows.assert_ok();
    let csv = get(&app, &ada, &format!("/versions/{v}/download/csv")).await;
    csv.assert_ok();
    // A value that a spreadsheet would run is made harmless, as for a map.
    assert_eq!(csv.text(), "code,people\r\n007,5\r\n'=1+1,7\r\n040,11\r\n");
    get(&app, &ada, &format!("/versions/{v}/download/geojson"))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn a_table_cannot_become_a_layer_or_a_chart(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let ada = user().await?;
    let (dataset, version) = table_of(&app, &ada).await?;
    let made = draft_by(&ada, PresentationKind::Map, &json!({ "title": "People" })).await?;

    let page = get(&app, &ada, &format!("/presentations/{}/edit", made.id))
        .await
        .assert_inertia()
        .reload_only(&["choices"])
        .await;
    assert_eq!(page.prop("choices"), Some(&json!([])));
    let page = get(&app, &ada, &format!("/datasets/{}", dataset.id))
        .await
        .assert_inertia();
    assert_eq!(page.prop("viewer").expect("the viewer")["can_map"], false);
    let layer = json!({ "title": "People", "layers": [{ "id": "a", "version_id": version.id }] });
    save(&app, &made, &ada, 0, &layer).await.assert_status(422);

    Ok(())
}

#[laravel::test]
async fn opening_a_table_lists_its_columns(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (_, version) = table_of(&app, &ada).await?;

    // What the page that opens a dataset further lists, so that no column goes out unseen.
    let listed = serde_json::to_value(openness::contents(&version).await?)?;
    assert_eq!(
        listed["layers"],
        json!([{ "name": "population", "columns": ["code", "people"] }])
    );

    Ok(())
}

#[laravel::test]
async fn stac_gives_a_table_without_a_place(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = table_of(&app, &ada).await?;

    let token = token(&ada, Holder::Script).await?;
    let response = app
        .get(format!("/api/stac/collections/datasets/items/{}", dataset.id))
        .token(token.plain_text())
        .await;
    response.assert_ok();
    let item: Value = response.json();
    assert_eq!(item["geometry"], Value::Null);
    assert!(item.get("bbox").is_none(), "{item}");

    Ok(())
}

/// The page has no map to say what kind of thing this is, and offers the columns in case they are places after all.
#[laravel::test]
async fn the_page_of_a_table_says_so_and_offers_its_columns(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, mut version) = table_of(&app, &ada).await?;
    update!(version {
        points_from: json!({"columns": ["code", "people"], "chosen": null}),
    })
    .await?;

    let address = format!("/datasets/{}", dataset.id);
    let page = get(&app, &ada, &address).await.assert_ok().assert_inertia();
    assert_eq!(page.prop("file").expect("a file")["ready"]["kind"], "table");
    assert_eq!(
        page.prop("uploads").expect("uploads")["latest"]["points_from"]["columns"],
        json!(["code", "people"])
    );

    // Not once it is withdrawn, because choosing would serve the file again.
    update!(version {
        withdrawn_at: laravel::now(),
    })
    .await?;
    let page = get(&app, &ada, &address).await.assert_inertia();
    assert_eq!(
        page.prop("uploads").expect("uploads")["latest"]["points_from"],
        Value::Null
    );

    Ok(())
}

#[laravel::test]
async fn what_opens_with_a_table_is_said_without_a_map(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = table_of(&app, &ada).await?;

    let opening = serde_json::to_value(openness::opening(&dataset).await?)?;
    assert_eq!(opening["versions"][0]["has_map"], false);

    Ok(())
}

/// A script and an assistant get from a table what they get from a vector file, apart from maps.
#[laravel::test]
async fn programs_and_assistants_find_a_table_and_ask_about_its_rows(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (mut dataset, version) = table_of(&app, &ada).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let (d, v) = (dataset.id, version.id);
    let summary = json!({ "summaries": [{ "of": "sum", "column": "people" }] });

    let script = token(&ada, Holder::Script).await?;
    let script = script.plain_text();
    let shown: Value = app.get(format!("/api/datasets/{d}")).token(script).await.json();
    assert_eq!(shown["version"]["kind"], "table", "{shown}");
    let rows: Value = app
        .post(format!("/api/versions/{v}/rows"))
        .json(json!({}))
        .token(script)
        .await
        .json();
    assert_eq!(rows["rows"].as_array().map(Vec::len), Some(3), "{rows}");
    let sums: Value = app
        .post(format!("/api/versions/{v}/summary"))
        .json(summary.clone())
        .token(script)
        .await
        .json();
    assert_eq!(sums["groups"][0]["summaries"], json!([23]), "{sums}");

    let assistant = token(&ada, Holder::Assistant).await?;
    let secret = assistant.plain_text();
    let found = call(&app, secret, "find_datasets", json!({ "kind": "table" })).await;
    assert_eq!(found["structuredContent"]["datasets"][0]["id"], json!(d), "{found}");
    let described = call(&app, secret, "get_dataset", json!({ "dataset_id": d })).await;
    let file = &described["structuredContent"]["version"]["file"];
    assert_eq!(file["layers"][0]["columns"][1]["name"], "people", "{described}");
    let rows = call(&app, secret, "read_rows", json!({ "dataset_id": d })).await;
    assert_eq!(
        rows["structuredContent"]["rows"].as_array().map(Vec::len),
        Some(3),
        "{rows}"
    );
    let asked = json!({ "dataset_id": d, "question": summary });
    let sums = call(&app, secret, "summarise_rows", asked).await;
    assert_eq!(
        sums["structuredContent"]["groups"][0]["summaries"],
        json!([23]),
        "{sums}"
    );

    Ok(())
}
