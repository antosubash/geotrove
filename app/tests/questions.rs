//! Questions about the values in a dataset, through the API and MCP. `crates/tables/tests` compares the answers with
//! GDAL's, and the access tests say who gets one.
mod support;

use std::num::NonZeroU32;

use app::models::{AccessLog, Dataset, DatasetVersion, User, Way};
use app::services::tokens::{self, Holder};
use app::settings;
use laravel::axum::http::Method;
use laravel::feature;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::mcp::call;
use support::{dataset_of, grant, raster, user, vector};

async fn cities(app: &Application, owner: &User) -> laravel::Result<(Dataset, DatasetVersion)> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let (_dir, file) = vector::cities();
    let version = vector::vector_version(app, &dataset, &file).await?;

    Ok((dataset, version))
}

async fn token(user: &User, holder: Holder) -> laravel::Result<String> {
    Ok(tokens::issue(user, "Test", holder, false, 30)
        .await?
        .plain_text()
        .to_owned())
}

fn largest() -> Value {
    json!({
        "columns": ["name", "people"],
        "filters": [{ "column": "people", "is": "at_least", "value": 1_000_000 }],
        "sort": { "column": "people", "descending": true },
        "limit": 2,
    })
}

fn by_country() -> Value {
    json!({
        "group_by": ["country"],
        "summaries": [{ "of": "max", "column": "people" }, { "of": "count", "column": "name" }],
        "limit": 1,
    })
}

fn in_steps() -> Value {
    json!({
        "group_by": [{ "column": "people", "step": 1_000_000 }],
        "in_order": true,
    })
}

#[laravel::test]
async fn scripts_and_assistants_get_the_same_answers(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, version) = cities(&app, &ada).await?;
    let (script, assistant) = (
        token(&ada, Holder::Script).await?,
        token(&ada, Holder::Assistant).await?,
    );

    for (address, tool, question) in [
        ("rows", "read_rows", largest()),
        ("summary", "summarise_rows", by_country()),
        ("summary", "summarise_rows", in_steps()),
    ] {
        let answer = app
            .post(format!("/api/versions/{}/{address}", version.id))
            .token(&script)
            .json(&question)
            .await;
        answer.assert_ok();
        let answer: Value = answer.json();
        let same = call(
            &app,
            &assistant,
            tool,
            json!({ "dataset_id": dataset.id, "question": question }),
        )
        .await;
        assert_eq!(same["structuredContent"], answer, "{tool}");

        match tool {
            "read_rows" => {
                assert_eq!(answer["columns"][1], json!({ "name": "people", "type": "integer" }));
                assert_eq!(answer["rows"], json!([["Istanbul", 10_061_000], ["Paris", 9_904_000]]));
            }
            _ if question["in_order"] == true => {
                let groups = answer["groups"].as_array().unwrap();
                let starts: Vec<_> = groups.iter().map(|group| group["values"][0].as_i64()).collect();
                assert!(starts.is_sorted() && starts.len() > 5, "{starts:?}");
                assert_eq!(starts.last(), Some(&Some(10_000_000)));
            }
            _ => {
                assert_eq!(answer["fitting"], 48);
                assert_eq!(
                    answer["groups"],
                    json!([
                        { "values": ["Turkey"], "rows": 1, "summaries": [10_061_000, 1] },
                    ])
                );
            }
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_question_that_cannot_be_answered_says_why(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, mut version) = cities(&app, &ada).await?;
    let (script, assistant) = (
        token(&ada, Holder::Script).await?,
        token(&ada, Holder::Assistant).await?,
    );
    let address = format!("/api/versions/{}/rows", version.id);

    for (question, field, says) in [
        (json!({ "columns": ["height"] }), "columns.0", "no such column"),
        (json!({ "layer": 2 }), "layer", "1 layer."),
        (json!({ "limit": 1000 }), "limit", "1 to 100"),
    ] {
        let refused = app.post(&address).token(&script).json(&question).await;
        assert_eq!(refused.status(), 422, "{question}");
        let errors = refused.json()["errors"][field].to_string();
        assert!(errors.contains(says), "{question}: {errors}");
        let refused = call(
            &app,
            &assistant,
            "read_rows",
            json!({ "dataset_id": dataset.id, "question": question }),
        )
        .await;
        assert_eq!(refused["isError"], true);
        assert!(
            refused["content"][0]["text"]
                .as_str()
                .is_some_and(|text| text.starts_with(field) && text.contains(says)),
            "{refused}"
        );
    }
    // A misspelled filter would otherwise give every row.
    let misspelled = json!({ "filter": [] });
    assert_eq!(app.post(&address).token(&script).json(&misspelled).await.status(), 422);
    assert_eq!(app.post(&address).token(&script).body("{").await.status(), 400);

    // A version from before tables were kept.
    let mut facts = version.meta.clone().expect("facts");
    facts["tables"] = json!(0);
    update!(version { meta: facts }).await?;
    let refused = app.post(&address).token(&script).json(json!({})).await;
    assert_eq!(refused.status(), 422);
    assert!(refused.text().contains("uploaded again"), "{}", refused.text());

    let (_dir, file) = raster::elevation();
    let picture = raster::raster_version(&app, &dataset_of(&ada).await?, &file).await?;
    let refused = app
        .post(format!("/api/versions/{}/summary", picture.id))
        .token(&script)
        .json(json!({}))
        .await;
    assert_eq!(refused.status(), 422);
    // None of these was an answer.
    assert_eq!(AccessLog::query().count().await?, 0);

    Ok(())
}

/// Otherwise a wrong question would show that a hidden version exists.
#[laravel::test]
async fn access_comes_before_the_question(app: Application) -> laravel::Result<()> {
    let (_, version) = cities(&app, &user().await?).await?;
    let stranger = token(&user().await?, Holder::Script).await?;
    let missing = laravel::str::uuid7();
    for question in [json!({}), json!({ "limit": 0 }), json!({ "nonsense": 1 })] {
        let ask = async |id| {
            let address = format!("/api/versions/{id}/rows");
            app.post(address).token(&stranger).json(&question).await
        };
        let (hidden, nothing) = (ask(version.id).await, ask(missing).await);
        assert_eq!(hidden.status(), 404);
        assert_eq!(hidden.text(), nothing.text(), "{question}");
    }

    Ok(())
}

#[laravel::test]
async fn the_owner_sees_who_asked(app: Application) -> laravel::Result<()> {
    let (dataset, version) = cities(&app, &user().await?).await?;
    let ben = user().await?;
    grant(&dataset, &ben, None).await?;
    let (script, assistant) = (
        token(&ben, Holder::Script).await?,
        token(&ben, Holder::Assistant).await?,
    );
    for _ in 0..2 {
        app.post(format!("/api/versions/{}/rows", version.id))
            .token(&script)
            .json(json!({}))
            .await
            .assert_ok();
        call(&app, &assistant, "summarise_rows", json!({ "dataset_id": dataset.id })).await;
    }
    let written = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
    let ways: Vec<Way> = written.iter().map(|line| line.through).collect();
    assert_eq!(ways, [Way::Script, Way::Assistant]);
    assert!(written.iter().all(|line| line.version_id == Some(version.id)));

    Ok(())
}

#[laravel::test]
async fn an_administrator_can_limit_questions(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, version) = cities(&app, &ada).await?;
    let (script, assistant) = (
        token(&ada, Holder::Script).await?,
        token(&ada, Holder::Assistant).await?,
    );
    feature::activate_with(settings::questions_per_minute, NonZeroU32::new(2).expect("not zero")).await?;

    let ask = async || {
        let address = format!("/api/versions/{}/summary", version.id);
        app.post(address).token(&script).json(json!({})).await.status()
    };
    assert_eq!(
        [ask().await, ask().await, ask().await].map(|status| status.as_u16()),
        [200, 200, 429]
    );
    // Each token has a count of its own.
    let one = json!({ "dataset_id": dataset.id });
    for refused in [false, false, true] {
        let result = call(&app, &assistant, "read_rows", one.clone()).await;
        assert_eq!(result["isError"] == true, refused, "{result}");
    }

    Ok(())
}

#[laravel::test]
async fn a_raster_gives_its_value_at_a_place(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let mut dataset = dataset_of(&ada).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let (_dir, file) = raster::elevation();
    let version = raster::raster_version(&app, &dataset, &file).await?;
    let (script, assistant) = (
        token(&ada, Holder::Script).await?,
        token(&ada, Holder::Assistant).await?,
    );
    let ask = async |place: Value| {
        let address = format!("/api/versions/{}/values", version.id);
        let answer = app.post(address).token(&script).json(&place).await;
        let same = call(
            &app,
            &assistant,
            "read_values",
            json!({ "dataset_id": dataset.id, "place": place }),
        )
        .await;
        (answer, same)
    };

    let (answer, same) = ask(json!({ "longitude": raster::LONGITUDE, "latitude": raster::LATITUDE })).await;
    answer.assert_ok();
    let answer: Value = answer.json();
    assert_eq!(same["structuredContent"], answer);
    let place = format!("{} {}", raster::LONGITUDE, raster::LATITUDE);
    let out = std::process::Command::new("sh")
        .args([
            "-c",
            "echo \"$1\" | gdallocationinfo -valonly -wgs84 \"$2\"",
            "sh",
            &place,
        ])
        .arg(&file)
        .output()?;
    let gdal: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().expect("a number");
    let value = answer["values"][0].as_f64().expect("a value");
    assert!((value - gdal).abs() < 0.001, "{value} is not {gdal}");
    assert_eq!((&answer["inside"], &answer["bands"]), (&json!(true), &json!(1)));

    // A tap on the map asks for the same.
    let tapped = app
        .get(format!(
            "/versions/{}/values/{}/{}",
            version.id,
            raster::LONGITUDE,
            raster::LATITUDE
        ))
        .acting_as(&ada)
        .await;
    assert_eq!(tapped.assert_ok().json(), answer);
    let nowhere = app
        .get(format!("/versions/{}/values/NaN/0", version.id))
        .header("accept", "application/json")
        .acting_as(&ada)
        .await;
    assert_eq!(nowhere.status(), 422);

    let (answer, _) = ask(json!({ "longitude": -100.0, "latitude": 0.0 })).await;
    let answer: Value = answer.json();
    assert_eq!(answer, json!({ "inside": false, "values": [], "bands": 1 }));

    let (answer, same) = ask(json!({ "longitude": 181.0, "latitude": 0.0 })).await;
    assert_eq!(answer.status(), 422);
    assert!(answer.json()["errors"]["longitude"].is_array());
    let said = same["content"][0]["text"].as_str();
    assert!(said.is_some_and(|text| text.starts_with("longitude: ")), "{same}");

    let (_, rows) = cities(&app, &ada).await?;
    let refused = app
        .post(format!("/api/versions/{}/values", rows.id))
        .token(&script)
        .json(json!({ "longitude": 0.0, "latitude": 0.0 }))
        .await;
    assert_eq!(refused.status(), 422);

    Ok(())
}

/// The owner sees who read a value, and `HEAD` reads none.
#[laravel::test]
async fn a_tap_on_a_raster_counts_as_opening(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let dataset = dataset_of(&ada).await?;
    grant(&dataset, &ben, None).await?;
    let (_dir, file) = raster::elevation();
    let version = raster::raster_version(&app, &dataset, &file).await?;
    let address = format!(
        "/versions/{}/values/{}/{}",
        version.id,
        raster::LONGITUDE,
        raster::LATITUDE
    );
    for (method, lines) in [(Method::HEAD, 0), (Method::GET, 1)] {
        app.request(method, &address).acting_as(&ben).await.assert_ok();
        assert_eq!(AccessLog::query().count().await?, lines);
    }

    Ok(())
}
