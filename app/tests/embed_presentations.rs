//! Maps, stories and dashboards on another website: whoever asks gets what a guest gets.
mod support;

use app::models::presentation::Content;
use app::models::{AgreedAccess, DatasetVersion, Presentation, PresentationKind, ProjectAccess, User};
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::levels::open;
use support::presentations::{KINDS, content_with, draft_by, publish_in};
use support::{People, comparable, people, project_of, vector};

/// A dashboard about the cities with a map and a chart, published for everyone by the owner of the dataset.
struct Case {
    people: People,
    version: DatasetVersion,
    made: Presentation,
}

async fn case(app: &Application) -> laravel::Result<Case> {
    let people = people().await?;
    let (_dir, file) = vector::cities();
    let version = vector::vector_version(app, &people.dataset, &file).await?;
    let content = json!({
        "title": "Cities of the world",
        "layers": [{ "id": "cities", "version_id": version.id, "title": "Places" }],
        "tiles": [
            { "id": "note", "type": "text", "text": "All cities." },
            { "id": "tile", "type": "bars", "chart": { "id": "chart", "version_id": version.id, "question": {
                "group_by": ["country"], "summaries": [{ "of": "sum", "column": "people" }] } } },
            { "id": "map", "type": "map" },
        ],
    });
    let owner = people.named("owner");
    let mut made = draft_by(owner, PresentationKind::Dashboard, &content).await?;
    publish_in(&mut made, &project_of(owner, ProjectAccess::Public).await?).await?;

    Ok(Case { people, version, made })
}

fn page(made: &Presentation) -> String {
    format!("/embed/presentations/{}", made.id)
}

fn chart(made: &Presentation) -> String {
    format!("{}/charts/chart", page(made))
}

async fn get(app: &Application, url: &str, person: Option<&User>) -> TestResponse {
    let request = app.get(url);
    match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    }
}

/// Other websites may frame it, and it leaves nothing in the browser.
fn assert_for_other_websites(response: &TestResponse, url: &str) {
    assert_eq!(
        response.header("content-security-policy"),
        Some("frame-ancestors *"),
        "{url}"
    );
    assert!(response.header("set-cookie").is_none(), "{url}");
}

/// What the page hands to its script.
fn handed_over(response: &TestResponse) -> Value {
    let text = response.text();
    let from = text.split_once(r#"data-page=""#).expect("the data of the page").1;
    let escaped = from.split_once('"').expect("its end").0;
    let read = escaped
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");

    serde_json::from_str(&read).expect("JSON")
}

#[laravel::test]
async fn a_presentation_for_everyone_is_shown_in_a_frame_without_a_cookie(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    open(&it.people, Some(AgreedAccess::Public), None).await?;

    let response = app.get(page(&it.made)).await;
    response.assert_ok();
    assert_for_other_websites(&response, "page");
    let data = handed_over(&response);
    assert_eq!(data["presentation"]["kind"], "dashboard");
    assert_eq!(data["content"]["title"], "Cities of the world");
    assert_eq!(data["content"]["tiles"].as_array().map(Vec::len), Some(3));
    assert!(data["maps"][it.version.id.to_string()].is_object());
    assert_eq!(data["sources"][0]["version_id"], it.version.id.to_string());
    assert!(
        data["link"]
            .as_str()
            .is_some_and(|link| link.ends_with(&format!("/presentations/{}", it.made.id)))
    );

    let numbers = app.get(chart(&it.made)).await;
    numbers.assert_ok();
    assert_for_other_websites(&numbers, "chart");
    assert!(
        numbers.json()["groups"]
            .as_array()
            .is_some_and(|groups| !groups.is_empty())
    );

    Ok(())
}

#[laravel::test]
async fn it_holds_only_what_a_guest_may_open_also_for_the_owner(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let owner = it.people.named("owner");

    for person in [None, Some(owner)] {
        let response = get(&app, &page(&it.made), person).await;
        response.assert_ok();
        response.assert_dont_see(&it.version.id.to_string());
        response.assert_dont_see(&it.people.dataset.title);
        let data = handed_over(&response);
        assert_eq!(data["content"]["tiles"].as_array().map(Vec::len), Some(1), "the text");
        assert_eq!(data["sources"], json!([]));
        assert_eq!(data["maps"], json!({}));
        get(&app, &chart(&it.made), person).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn one_that_is_not_for_everyone_is_not_found_by_anyone(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    open(&it.people, Some(AgreedAccess::Public), None).await?;
    let owner = it.people.named("owner");
    let missing = format!("/embed/presentations/{}", Uuid::new_v4());
    let nothing = comparable(&app.get(&missing).await, &missing);

    // In a project that only staff see, in a public one without the approval, and never published.
    let mut shared = draft_by(owner, PresentationKind::Map, &json!({ "title": "Shared" })).await?;
    publish_in(&mut shared, &project_of(owner, ProjectAccess::Internal).await?).await?;
    let mut held = draft_by(owner, PresentationKind::Map, &json!({ "title": "Held" })).await?;
    publish_in(&mut held, &project_of(owner, ProjectAccess::Public).await?).await?;
    update!(held { for_everyone: false }).await?;
    let draft = draft_by(owner, PresentationKind::Map, &json!({ "title": "Draft" })).await?;

    for made in [&shared, &held, &draft] {
        for person in [None, Some(owner)] {
            let response = get(&app, &page(made), person).await;
            response.assert_not_found();
            assert_for_other_websites(&response, &page(made));
            assert_eq!(comparable(&response, &page(made)), nothing);
            get(&app, &chart(made), person).await.assert_not_found();
        }
    }

    Ok(())
}

/// Each kind has its frame, and the institute's language or the one named.
#[laravel::test]
async fn each_kind_is_shown_in_the_language_that_is_named(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    open(&it.people, Some(AgreedAccess::Public), None).await?;
    let owner = it.people.named("owner");
    let project = project_of(owner, ProjectAccess::Public).await?;

    for kind in KINDS {
        let content = content_with(kind, it.version.id, "seen");
        serde_json::from_value::<Content>(content.clone())?;
        let mut made = draft_by(owner, kind, &content).await?;
        publish_in(&mut made, &project).await?;
        let response = app.get(format!("{}?lang=de", page(&made))).await;
        response.assert_ok().assert_see(r#"<html lang="de">"#);
    }

    Ok(())
}

#[laravel::test]
async fn the_page_offers_the_lines_only_for_one_that_is_for_everyone(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let owner = it.people.named("owner");
    let address = format!("/presentations/{}", it.made.id);
    let embed = async || {
        let response = get(&app, &address, Some(owner)).await;
        response.assert_ok().assert_inertia().prop("embed").cloned()
    };

    let offered = embed().await.expect("the address of the frame");
    assert!(offered.as_str().is_some_and(|url| url.ends_with(&page(&it.made))));

    let mut made = Presentation::find_or_fail(it.made.id).await?;
    update!(made { for_everyone: false }).await?;
    assert_eq!(embed().await, Some(Value::Null));

    Ok(())
}

#[laravel::test]
async fn a_chart_says_why_not_in_the_language_of_the_frame(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    open(&it.people, Some(AgreedAccess::Public), None).await?;

    let refused = app
        .get(format!("{}?choice=none&lang=de", chart(&it.made)))
        .header("accept", "application/json")
        .await;

    refused.assert_status(422);
    assert_eq!(refused.json()["message"], "Dieser Wert kann nicht gewählt werden.");

    Ok(())
}
