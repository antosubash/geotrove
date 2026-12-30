//! Maps, stories and dashboards through the tools at `/mcp`. `access-tools.json` tests who gets which answer.
mod support;

use app::models::{Presentation, PresentationKind, ProjectAccess, User};
use app::services::tokens::{self, Holder};
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::mcp::call;
use support::presentation_reviewing::open_to_everyone;
use support::presentations::{draft_by, now, publish, publish_in, save, vector_of};
use support::{dataset_of, project_of, user};

async fn assistant(user: &User, may_write: bool) -> laravel::Result<String> {
    Ok(tokens::issue(user, "test", Holder::Assistant, may_write, 1)
        .await?
        .plain_text()
        .to_owned())
}

/// A story with a map of one file, and a chart of it.
fn story_of(title: &str, version: Uuid) -> Value {
    json!({
        "title": title,
        "layers": [{ "id": "rain", "version_id": version }],
        "sections": [{ "id": "spring", "text": "It began in spring.", "shown": ["rain"] }],
    })
}

async fn public_version() -> laravel::Result<Uuid> {
    let dataset = dataset_of(&user().await?).await?;
    let version = vector_of(&dataset).await?;
    open_to_everyone(&dataset).await?;

    Ok(version.id)
}

fn read(presentation_id: &str, draft: bool) -> Value {
    json!({ "presentation_id": presentation_id, "draft": draft })
}

#[laravel::test]
async fn an_assistant_prepares_a_story_and_its_person_publishes_it(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada, true).await?;
    let project = project_of(&ada, ProjectAccess::Public).await?;
    let content = story_of("Rain", public_version().await?);

    let made = call(
        &app,
        &secret,
        "create_presentation",
        json!({ "kind": "story", "content": content }),
    )
    .await;
    assert_ne!(made["isError"], true, "{made}");
    let made = &made["structuredContent"];
    let id = made["id"].as_str().expect("an id");
    assert!(
        made["page"]
            .as_str()
            .expect("a page")
            .ends_with(&format!("/presentations/{id}/publish"))
    );
    assert!(
        made["next"].as_str().expect("words").contains("Only they can publish"),
        "{made}"
    );
    // Nobody else reads it.
    app.get(format!("/presentations/{id}")).await.assert_not_found();

    let draft = call(&app, &secret, "get_presentation", read(id, true)).await;
    let mut content = draft["structuredContent"]["content"].clone();
    content["title"] = json!("Two dry years");
    let change = json!({ "presentation_id": id, "revision": 0, "content": content });
    let changed = call(&app, &secret, "edit_presentation", change.clone()).await;
    assert_eq!(changed["structuredContent"]["revision"], 1, "{changed}");
    let mut stale = change;
    stale["content"]["title"] = json!("Three dry years");
    let stale = call(&app, &secret, "edit_presentation", stale).await;
    assert_eq!(stale["isError"], true, "{stale}");

    // The click.
    let presentation = Presentation::find_or_fail(id.parse::<Uuid>()?).await?;
    publish(&app, &presentation, &ada, project.id, 1)
        .await
        .assert_valid(&[]);

    let found = call(&app, &secret, "find_presentations", json!({ "words": "dry YEARS" })).await;
    let found = &found["structuredContent"];
    assert_eq!(found["total"], 1, "{found}");
    assert_eq!(found["presentations"][0]["id"], id);
    assert_eq!(found["presentations"][0]["published"], true);
    let shown = call(&app, &secret, "get_presentation", read(id, false)).await;
    let shown = &shown["structuredContent"];
    assert_eq!(shown["content"]["title"], "Two dry years", "{shown}");
    assert_eq!(shown["sources"].as_array().map(Vec::len), Some(1));

    Ok(())
}

#[laravel::test]
async fn a_dataset_kept_from_assistants_cannot_be_put_into_a_draft(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada, true).await?;
    // Hers, and still kept from her assistant.
    let kept = vector_of(&dataset_of(&ada).await?).await?;
    let create = |version: Uuid| json!({ "kind": "story", "content": story_of("Rain", version) });

    let refused = call(&app, &secret, "create_presentation", create(kept.id)).await;
    assert_eq!(refused["isError"], true, "{refused}");
    let missing = call(&app, &secret, "create_presentation", create(laravel::str::uuid7())).await;
    assert_eq!(refused, missing);
    assert_eq!(Presentation::query().count().await?, 0);

    let made = call(&app, &secret, "create_presentation", create(public_version().await?)).await;
    let id = made["structuredContent"]["id"].as_str().expect("an id").to_owned();
    let change = |version: Uuid| json!({ "presentation_id": id, "revision": 0, "content": story_of("Snow", version) });
    let refused = call(&app, &secret, "edit_presentation", change(kept.id)).await;
    assert_eq!(refused["isError"], true, "{refused}");
    let missing = call(&app, &secret, "edit_presentation", change(laravel::str::uuid7())).await;
    assert_eq!(refused, missing);

    Ok(())
}

#[laravel::test]
async fn a_draft_that_holds_such_a_dataset_answers_like_one_that_does_not_exist(
    app: Application,
) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada, true).await?;
    let kept = vector_of(&dataset_of(&ada).await?).await?;
    let mut made = draft_by(&ada, PresentationKind::Story, &story_of("Secret harvest", kept.id)).await?;
    // The switch for the draft does not open the datasets in it.
    update!(made {
        open_to_assistants: true
    })
    .await?;
    let id = made.id.to_string();
    let nothing = laravel::str::uuid7().to_string();
    let change = |id: &str| json!({ "presentation_id": id, "revision": 0, "content": { "title": "Snow" } });

    for draft in [false, true] {
        let hidden = call(&app, &secret, "get_presentation", read(&id, draft)).await;
        assert_eq!(hidden["isError"], true, "{hidden}");
        assert_eq!(
            hidden,
            call(&app, &secret, "get_presentation", read(&nothing, draft)).await
        );
    }
    let hidden = call(&app, &secret, "edit_presentation", change(&id)).await;
    assert_eq!(hidden["isError"], true, "{hidden}");
    assert_eq!(hidden, call(&app, &secret, "edit_presentation", change(&nothing)).await);
    let found = call(&app, &secret, "find_presentations", json!({})).await;
    assert_eq!(found["structuredContent"]["total"], 0, "{found}");
    assert_eq!(now(&made).await?.revision, 0);

    Ok(())
}

#[laravel::test]
async fn once_a_person_changes_the_draft_of_an_assistant_it_needs_their_switch(
    app: Application,
) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada, true).await?;
    let new = json!({ "kind": "map", "content": { "title": "Rain" } });
    let made = call(&app, &secret, "create_presentation", new).await;
    let id = made["structuredContent"]["id"].as_str().expect("an id").to_owned();
    let mut presentation = Presentation::find_or_fail(id.parse::<Uuid>()?).await?;

    let theirs = json!({ "title": "Harvest" });
    save(&app, &presentation, &ada, 0, &theirs).await.assert_ok();
    let hidden = call(&app, &secret, "get_presentation", read(&id, true)).await;
    assert_eq!(hidden["isError"], true, "{hidden}");

    presentation = now(&presentation).await?;
    update!(presentation {
        open_to_assistants: true
    })
    .await?;
    let shown = call(&app, &secret, "get_presentation", read(&id, true)).await;
    assert_eq!(shown["structuredContent"]["content"]["title"], "Harvest", "{shown}");

    Ok(())
}

#[laravel::test]
async fn a_change_to_the_draft_of_something_published_changes_nothing_for_readers(
    app: Application,
) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada, true).await?;
    let project = project_of(&ada, ProjectAccess::Public).await?;
    let mut made = draft_by(&ada, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    publish_in(&mut made, &project).await?;
    update!(made {
        open_to_assistants: true
    })
    .await?;
    let id = made.id.to_string();

    let change = json!({ "presentation_id": id, "revision": 0, "content": { "title": "Hidden harvest" } });
    let changed = call(&app, &secret, "edit_presentation", change).await;
    assert_ne!(changed["isError"], true, "{changed}");

    let shown = call(&app, &secret, "get_presentation", read(&id, false)).await;
    assert_eq!(shown["structuredContent"]["content"]["title"], "Rain", "{shown}");
    app.get(format!("/presentations/{id}"))
        .await
        .assert_dont_see("Hidden harvest");
    // Found by both of its titles, and both are told.
    for words in ["rain", "harvest"] {
        let found = call(&app, &secret, "find_presentations", json!({ "words": words })).await;
        let row = &found["structuredContent"]["presentations"][0];
        assert_eq!(row["title"], "Hidden harvest", "{words}: {found}");
        assert_eq!(row["published_title"], "Rain", "{words}: {found}");
    }

    Ok(())
}

#[laravel::test]
async fn the_list_tells_nothing_of_a_closed_draft(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada, false).await?;
    let project = project_of(&ada, ProjectAccess::Public).await?;
    let mut made = draft_by(&ada, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    publish_in(&mut made, &project).await?;
    update!(made {
        draft: json!({ "title": "Hidden harvest" })
    })
    .await?;

    let find = |arguments: Value| call(&app, &secret, "find_presentations", arguments);
    let by_draft = find(json!({ "words": "harvest" })).await;
    assert_eq!(by_draft["structuredContent"]["total"], 0, "{by_draft}");
    let listed = find(json!({ "project_id": project.id, "kind": "map" })).await;
    assert_eq!(listed["structuredContent"]["presentations"][0]["title"], "Rain");
    assert_eq!(listed["structuredContent"]["presentations"][0]["draft"], false);
    assert!(!listed.to_string().contains("harvest"), "{listed}");
    for words in ["a ".repeat(101), "a\u{0}b".to_owned()] {
        let refused = find(json!({ "words": words })).await;
        assert_eq!(refused["isError"], true, "{refused}");
    }
    let other = find(json!({ "kind": "story" })).await;
    assert_eq!(other["structuredContent"]["total"], 0, "{other}");

    // A token that only reads changes nothing.
    let new = json!({ "kind": "map", "content": { "title": "Snow" } });
    let refused = call(&app, &secret, "create_presentation", new).await;
    assert_eq!(refused["isError"], true, "{refused}");
    let change = json!({ "presentation_id": made.id, "revision": 0, "content": { "title": "Snow" } });
    let refused = call(&app, &secret, "edit_presentation", change).await;
    assert_eq!(refused["isError"], true, "{refused}");
    assert_eq!(Presentation::query().count().await?, 1);

    Ok(())
}
