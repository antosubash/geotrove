//! Maps, stories and dashboards through the API. `access_matrix.rs` tests who may use each route.
mod support;

use app::models::{Dataset, Presentation, PresentationKind, ProjectAccess, User};
use app::services::tokens::{self, Holder};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::photos::{archive_of, check, photo};
use support::presentation_reviewing::{open_to_everyone, story};
use support::presentations::{draft_by, now, publish_in, vector_of};
use support::reviewing::{review_by, waiting};
use support::{dataset_of, group_of, project_of, user};

async fn token(user: &User, holder: Holder) -> laravel::Result<String> {
    Ok(tokens::issue(user, "test", holder, true, 1)
        .await?
        .plain_text()
        .to_owned())
}

fn layer(version: laravel::str::Uuid) -> Value {
    json!({ "id": version.to_string(), "version_id": version })
}

#[laravel::test]
async fn a_script_makes_a_map_from_three_datasets_and_publishes_it(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = token(&ada, Holder::Script).await?;
    let project = project_of(&ada, ProjectAccess::Public).await?;
    let mut layers = Vec::new();
    for _ in 0..3 {
        let version = vector_of(&dataset_of(&ada).await?).await?;
        layers.push(layer(version.id));
    }

    let made = app
        .post("/api/presentations")
        .token(&script)
        .json(json!({ "kind": "map", "content": { "title": "Rain", "layers": layers } }))
        .await;
    made.assert_created();
    let url = format!("/api/presentations/{}", made.json()["id"].as_str().expect("an id"));

    let draft = app.get(format!("{url}/draft")).token(&script).await.json();
    assert_eq!(draft["revision"], 0);
    assert_eq!(draft["content"], made.json()["content"]);
    // Nothing to read yet.
    let shown = app.get(&url).token(&script).await.json();
    assert_eq!(shown["content"], Value::Null);
    app.get(&url).await.assert_not_found();

    let publishing = json!({ "project": project.id, "revision": 0, "confirmed": true });
    let done = app.post(format!("{url}/publish")).token(&script).json(publishing).await;
    done.assert_ok().assert_json(json!({ "published": true }));
    let shown = app.get(&url).await.json();
    assert_eq!(
        shown["content"]["layers"].as_array().map(Vec::len),
        Some(0),
        "the datasets are private"
    );
    let shown = app.get(&url).token(&script).await.json();
    assert_eq!(shown["content"]["layers"].as_array().map(Vec::len), Some(3));
    assert_eq!(shown["sources"].as_array().map(Vec::len), Some(3));
    assert_eq!(shown["project"]["name"], "Alpine water");

    let listed = app.get("/api/presentations").token(&script).await.json();
    assert_eq!(listed["data"][0]["title"], "Rain");

    app.delete(format!("{url}/publish"))
        .token(&script)
        .await
        .assert_no_content();
    app.delete(&url).token(&script).await.assert_no_content();
    assert_eq!(Presentation::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_answer_leaves_out_what_the_person_or_their_assistant_may_not_open(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let project = project_of(&ada, ProjectAccess::Public).await?;
    let (public, private) = (dataset_of(&ada).await?, dataset_of(&ada).await?);
    open_to_everyone(&public).await?;
    let (public, private) = (vector_of(&public).await?, vector_of(&private).await?);
    let content = json!({ "title": "Rain", "layers": [layer(public.id), layer(private.id)] });
    let mut made = draft_by(&ada, PresentationKind::Map, &content).await?;
    publish_in(&mut made, &project).await?;
    let url = format!("/api/presentations/{}", made.id);

    let count = |shown: Value| shown["content"]["layers"].as_array().map(Vec::len);
    let theirs = token(&ada, Holder::Script).await?;
    assert_eq!(count(app.get(&url).token(&theirs).await.json()), Some(2));
    let others = token(&ben, Holder::Script).await?;
    let shown = app.get(&url).token(&others).await;
    assert_eq!(count(shown.json()), Some(1));
    assert!(!shown.json().to_string().contains(&private.id.to_string()));
    // Her assistant gets what a guest gets, until she lets assistants read the dataset.
    let assistant = token(&ada, Holder::Assistant).await?;
    let shown = app.get(&url).token(&assistant).await;
    assert_eq!(count(shown.json()), Some(1));
    assert!(!shown.json().to_string().contains(&private.id.to_string()));

    Ok(())
}

#[laravel::test]
async fn an_assistant_prepares_a_draft_and_leaves_the_rest_to_its_person(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let assistant = token(&ada, Holder::Assistant).await?;
    let project = project_of(&ada, ProjectAccess::Shared).await?;

    let made = app
        .post("/api/presentations")
        .token(&assistant)
        .json(json!({ "kind": "story", "content": { "title": "Rain" } }))
        .await;
    made.assert_created();
    let url = format!("/api/presentations/{}", made.json()["id"].as_str().expect("an id"));
    // Its own draft stays open to it.
    app.get(format!("{url}/draft")).token(&assistant).await.assert_ok();
    let change = json!({ "revision": 0, "content": { "title": "Snow" } });
    app.put(format!("{url}/draft"))
        .token(&assistant)
        .json(change)
        .await
        .assert_ok();

    let publishing = json!({ "project": project.id, "revision": 1, "confirmed": true });
    app.post(format!("{url}/publish"))
        .token(&assistant)
        .json(publishing)
        .await
        .assert_forbidden();
    app.delete(format!("{url}/publish"))
        .token(&assistant)
        .await
        .assert_forbidden();
    app.delete(&url).token(&assistant).await.assert_forbidden();
    let stored = Presentation::query().first_or_fail().await?;
    assert!(stored.published.is_none() && stored.drafted_through.is_some());

    Ok(())
}

#[laravel::test]
async fn an_assistant_gets_no_draft_with_a_photo(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let collection = dataset_of(&ada).await?;
    let version = archive_of(&collection).await?;
    let photo = photo(&version, "a.jpg", None).await?;
    check(&photo).await?;
    let content = json!({ "title": "Rain", "sections": [
        { "id": "a", "text": "Spring.", "photo": { "id": "p", "image_id": photo.id } },
    ] });
    let mut made = draft_by(&ada, PresentationKind::Story, &content).await?;
    // Assistants get no photos, also not of a collection that they may read.
    update!(made {
        open_to_assistants: true
    })
    .await?;
    let mut collection = Dataset::find_or_fail(collection.id).await?;
    update!(collection {
        open_to_assistants: true
    })
    .await?;
    let url = format!("/api/presentations/{}/draft", made.id);
    let (assistant, script) = (
        token(&ada, Holder::Assistant).await?,
        token(&ada, Holder::Script).await?,
    );

    app.get(&url).token(&assistant).await.assert_not_found();
    app.get(&url).token(&script).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_change_without_the_newest_revision_is_refused(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = token(&ada, Holder::Script).await?;
    let made = draft_by(&ada, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    let url = format!("/api/presentations/{}/draft", made.id);
    let put = |body: Value| app.put(&url).token(&script).json(body);

    put(json!({ "revision": 0, "content": { "title": "Snow" } }))
        .await
        .assert_ok();
    put(json!({ "revision": 0, "content": { "title": "Hail" } }))
        .await
        .assert_status(409);
    put(json!({ "content": { "title": "Hail" } })).await.assert_status(422);
    assert_eq!(now(&made).await?.draft["title"], "Snow");

    Ok(())
}

#[laravel::test]
async fn while_someone_reviews_a_script_opens_nothing_to_everyone(app: Application) -> laravel::Result<()> {
    let (ada, reviewer) = (user().await?, user().await?);
    let group = group_of(&[&reviewer]).await?;
    review_by(&group.name).await?;
    let script = token(&ada, Holder::Script).await?;
    let project = project_of(&ada, ProjectAccess::Public).await?;
    let made = draft_by(&ada, PresentationKind::Story, &story("Rain")).await?;
    let url = format!("/api/presentations/{}", made.id);
    let publishing = json!({ "project": project.id, "revision": 0, "confirmed": true });

    app.post(format!("{url}/publish"))
        .token(&script)
        .json(publishing.clone())
        .await
        .assert_status(422);
    let mut asking = publishing;
    asking["review"] = json!(true);
    app.post(format!("{url}/publish"))
        .token(&script)
        .json(asking)
        .await
        .assert_ok()
        .assert_json(json!({ "published": false }));

    assert!(waiting().await?.note.is_none());
    assert!(now(&made).await?.published.is_none());
    app.get(&url).await.assert_not_found();

    Ok(())
}
