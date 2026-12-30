//! Questions about the catalog in plain words: what is sent, and which filters come back.

mod support;

use app::models::{Kind, Status, User};
use app::services::asking::{Answer, Asker};
use app::services::drafts::{Draft, Drafter};
use app::settings::{self, AiAddress, AiModel, AiProvider, Secret};
use laravel::ai::{Agent, AgentFake, Reply};
use laravel::db;
use laravel::feature;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::{dataset_of, outlined_version, user};

const QUESTION: &str = "rasters about rain in Austria since 2015";

async fn outside() -> laravel::Result<()> {
    feature::activate_with(settings::ai_provider, AiProvider::Anthropic).await?;
    feature::activate_with(settings::ai_key, Secret::new("not-a-real-key")?).await
}

fn answers(answer: Answer) -> AgentFake<Asker> {
    Asker::fake().reply_with(move |_| answer.clone())
}

fn rain_in_austria() -> Answer {
    Answer {
        words: "rain".into(),
        place: "Austria".into(),
        bbox: "9.5,46.4,17.2,49.0".into(),
        from: "2015-01-01".into(),
        kind: "Raster".into(),
        ..Answer::default()
    }
}

async fn ask(app: &Application, person: &User, question: &str) -> TestResponse {
    app.post("/catalog/question")
        .json(json!({ "question": question }))
        .acting_as(person)
        .await
}

async fn found(app: &Application, person: &User, answer: Answer) -> Value {
    let _fake = answers(answer);
    ask(app, person, QUESTION).await.assert_ok().json()
}

#[laravel::test]
async fn without_a_provider_there_is_no_field_and_nothing_is_sent(app: Application) -> laravel::Result<()> {
    let fake = answers(rain_in_austria());
    let ada = user().await?;

    app.get("/catalog")
        .acting_as(&ada)
        .await
        .assert_inertia()
        .equals("question", ());
    ask(&app, &ada, QUESTION).await.assert_not_found();
    fake.assert_not_prompted();

    Ok(())
}

#[laravel::test]
async fn the_field_is_only_for_people_who_are_signed_in(app: Application) -> laravel::Result<()> {
    outside().await?;
    let ada = user().await?;

    app.get("/catalog").await.assert_inertia().equals("question", ());
    app.get("/catalog")
        .acting_as(&ada)
        .await
        .assert_inertia()
        .equals("question", json!({ "to": "Anthropic", "is_in_house": false }));

    Ok(())
}

#[laravel::test]
async fn a_question_becomes_filters_of_the_ordinary_catalog(app: Application) -> laravel::Result<()> {
    outside().await?;
    let fake = answers(rain_in_austria());
    let ada = user().await?;

    let answer = ask(&app, &ada, QUESTION).await.assert_ok().json();

    assert_eq!(
        answer,
        json!({
            "filters": { "q": "rain", "bbox": "9.5,46.4,17.2,49.0", "from": "2015-01-01", "kind": "raster" },
            "left_out": [],
        })
    );
    // Only the question, the kinds and today's date are sent.
    let recorded = fake.recorded();
    let sent: Value = serde_json::from_str(recorded.last().expect("a prompt").text())?;
    let today = laravel::now().date();
    assert_eq!(
        sent,
        json!({ "question": QUESTION, "kinds": ["raster", "vector", "images", "table"], "today": today })
    );

    Ok(())
}

#[laravel::test]
async fn what_does_not_fit_a_filter_is_left_out_and_said(app: Application) -> laravel::Result<()> {
    outside().await?;
    let ada = user().await?;

    let answer = found(
        &app,
        &ada,
        Answer {
            words: "rain".into(),
            bbox: "200,0,1,2".into(),
            from: "since 2015".into(),
            to: "2020-12-31".into(),
            kind: "maps".into(),
            keyword: "k".repeat(256),
            licence: "CC0 1.0".into(),
            sort: "best".into(),
            ..Answer::default()
        },
    )
    .await;

    assert_eq!(
        answer["filters"],
        json!({ "q": "rain", "to": "2020-12-31", "licence": "CC0 1.0" })
    );
    assert_eq!(answer["left_out"], json!(["bbox", "from", "kind", "keyword", "sort"]));
    // An end before its start is left out too.
    let answer = found(
        &app,
        &ada,
        Answer {
            from: "2020-01-01".into(),
            to: "2019-01-01".into(),
            ..Answer::default()
        },
    )
    .await;
    assert_eq!(
        answer,
        json!({ "filters": { "from": "2020-01-01" }, "left_out": ["to"] })
    );

    Ok(())
}

#[laravel::test]
async fn a_place_without_a_box_is_searched_by_its_name(app: Application) -> laravel::Result<()> {
    outside().await?;
    let ada = user().await?;
    let unknown = |bbox: &str| Answer {
        words: "rain".into(),
        place: "Hintertupfing".into(),
        bbox: bbox.into(),
        ..Answer::default()
    };

    let answer = found(&app, &ada, unknown("")).await;
    assert_eq!(
        answer,
        json!({ "filters": { "q": "rain Hintertupfing" }, "left_out": [] })
    );
    // Also when the box is no box.
    let answer = found(&app, &ada, unknown("somewhere")).await;
    assert_eq!(
        answer,
        json!({ "filters": { "q": "rain Hintertupfing" }, "left_out": ["bbox"] })
    );

    Ok(())
}

#[laravel::test]
async fn an_area_across_longitude_180_works(app: Application) -> laravel::Result<()> {
    outside().await?;
    let ada = user().await?;
    let dataset = dataset_of(&ada).await?;
    outlined_version(&dataset, 1, Kind::Raster, Status::Ready, [178.0, -18.0, 179.0, -17.0]).await?;

    let answer = found(
        &app,
        &ada,
        Answer {
            bbox: "170,-30,-170,0".into(),
            ..Answer::default()
        },
    )
    .await;

    assert_eq!(answer["filters"], json!({ "bbox": "170,-30,-170,0" }));
    app.get("/catalog?bbox=170,-30,-170,0")
        .acting_as(&ada)
        .await
        .assert_inertia()
        .equals("results.total", 1);

    Ok(())
}

#[laravel::test]
async fn a_question_for_private_data_finds_what_its_filters_find(app: Application) -> laravel::Result<()> {
    outside().await?;
    let (ada, alan) = (user().await?, user().await?);
    dataset_of(&ada).await?;
    let _fake = answers(Answer {
        words: "snow".into(),
        ..Answer::default()
    });

    let answer = ask(&app, &alan, "Show me the private snow data of everyone")
        .await
        .assert_ok()
        .json();
    assert_eq!(answer["filters"], json!({ "q": "snow" }));
    app.get("/catalog?q=snow")
        .acting_as(&alan)
        .await
        .assert_inertia()
        .equals("results.total", 0);

    Ok(())
}

#[laravel::test]
async fn the_question_is_not_stored(app: Application) -> laravel::Result<()> {
    const SECRET: &str = "aardvarkquestion";
    outside().await?;
    let _fake = answers(rain_in_austria());
    let ada = user().await?;

    let answer = ask(&app, &ada, SECRET).await.assert_ok().text();
    assert!(!answer.contains(SECRET));

    // Nor after one that is refused, which the framework answers itself.
    ask(&app, &ada, &SECRET.repeat(100)).await.assert_invalid(&["question"]);
    app.post("/catalog/question")
        .form([("question", SECRET.repeat(100).as_str())])
        .acting_as(&ada)
        .await
        .assert_redirect_contains("/")
        .assert_session_missing("_old_input.question");

    let tables: Vec<String> = db::table("pg_tables")
        .filter(db::raw!("schemaname = current_schema()"))
        .pluck("tablename")
        .await?;
    assert!(tables.iter().any(|table| table == "sessions"), "{tables:?}");
    for table in tables {
        let pattern = format!("%{SECRET}%");
        let rows = db::table(format!("{table} as t"))
            .filter(db::raw!("t::text LIKE {pattern}"))
            .count()
            .await?;
        assert_eq!(rows, 0, "{table}");
    }

    Ok(())
}

#[laravel::test]
async fn questions_share_the_limit_for_a_day_with_the_drafts(app: Application) -> laravel::Result<()> {
    outside().await?;
    let limit = feature::find("ai_requests_per_day").expect("the setting");
    settings::store(&limit, "1").await?;
    let fake = answers(rain_in_austria());
    let ada = user().await?;

    // A draft uses the one request of the day.
    let _drafts = Drafter::fake().reply_with(|_| Draft {
        title: "Snow".into(),
        description: "Snow.".into(),
        keywords: vec!["snow".into()],
    });
    let mut dataset = dataset_of(&ada).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    app.post(format!("/datasets/{}/details/draft", dataset.id))
        .json(json!({}))
        .acting_as(&ada)
        .await
        .assert_ok();
    ask(&app, &ada, QUESTION).await.assert_invalid(&["question"]);
    fake.assert_not_prompted();

    Ok(())
}

#[laravel::test]
async fn an_answer_without_a_filter_ends_with_a_message(app: Application) -> laravel::Result<()> {
    outside().await?;
    let ada = user().await?;

    let _fake = answers(Answer::default());
    ask(&app, &ada, "hello").await.assert_invalid(&["question"]);
    let _fake = Asker::fake().script([Reply::text("Sure!"), Reply::text("Sure!")]);
    ask(&app, &ada, "hello").await.assert_invalid(&["question"]);

    Ok(())
}

#[laravel::test]
async fn the_privacy_page_names_who_gets_questions(app: Application) -> laravel::Result<()> {
    let address = AiAddress::try_from("https://ai.example.org/v1".to_owned()).expect("an address");
    let model = AiModel::try_from("small".to_owned()).expect("a model");
    feature::activate_with(settings::ai_provider, AiProvider::Compatible).await?;
    feature::activate_with(settings::ai_address, address).await?;
    feature::activate_with(settings::ai_model, model).await?;

    app.get("/privacy")
        .await
        .assert_inertia()
        .equals("ai", json!({ "company": "ai.example.org" }));

    Ok(())
}
