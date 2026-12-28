//! What an assistant changes through the MCP server. `mcp_access.rs` tests who may use its tools.
mod support;

use app::models::{Dataset, Grant, GrantRole, User};
use app::policies::{Through, Visitor};
use app::services::details::{self, Details};
use app::services::large_files::LargeFiles;
use app::services::tokens::{self, Holder};
use app::services::uploads;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use serde_json::Value;
use support::mcp::call;
use support::{dataset_of, user, version_of};

async fn assistant(user: &User) -> laravel::Result<String> {
    let token = tokens::issue(user, "Test", Holder::Assistant, true, 30).await?;
    Ok(token.plain_text().to_owned())
}

/// A dataset that only its owner can open, and that assistants may read.
async fn open_dataset(owner: &User) -> laravel::Result<Dataset> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    Ok(dataset)
}

fn message(result: &Value) -> &str {
    assert_eq!(result["isError"], true, "{result}");
    result["content"][0]["text"].as_str().expect("a text")
}

#[laravel::test]
async fn an_assistant_creates_a_private_dataset(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada).await?;
    let new = json!({ "title": "  Snow depth ", "licence": "CC BY 4.0", "description": "" });
    let created = call(&app, &secret, "create_dataset", new).await;

    let dataset = Dataset::query().first_or_fail().await?;
    let shown = &created["structuredContent"];
    assert_eq!(shown["id"], json!(dataset.id), "{created}");
    let page = shown["page"].as_str().expect("a link");
    assert!(page.ends_with(&format!("/datasets/{}", dataset.id)), "{page}");
    assert_eq!((dataset.owner_id, dataset.title.as_str()), (ada.id, "Snow depth"));
    assert_eq!(dataset.description, "");
    assert!(!dataset.open_to_assistants && dataset.created_through.is_some());

    // It can help with the file, but does not read what it created.
    let one = json!({ "dataset_id": dataset.id });
    let upload = call(&app, &secret, "prepare_upload", one.clone()).await;
    assert_eq!(upload["structuredContent"]["page"], shown["page"], "{upload}");
    let command = format!("geotrove upload FILE --dataset {}", dataset.id);
    assert_eq!(upload["structuredContent"]["command"], command);
    message(&call(&app, &secret, "get_dataset", one).await);

    Ok(())
}

#[laravel::test]
async fn the_command_for_a_corrected_file_asks_for_a_note(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada).await?;
    let dataset = open_dataset(&ada).await?;
    version_of(&dataset).await?;

    let one = json!({ "dataset_id": dataset.id });
    let upload = call(&app, &secret, "prepare_upload", one).await;
    let command = format!("geotrove upload FILE --dataset {} --note \"NOTE\"", dataset.id);
    assert_eq!(upload["structuredContent"]["command"], command, "{upload}");

    Ok(())
}

/// Whoever runs the command may be signed in as the person, whose first file others would see at once.
#[laravel::test]
async fn the_command_is_given_only_for_a_file_that_waits(app: Application) -> laravel::Result<()> {
    let (ada, grace) = (user().await?, user().await?);
    let secret = assistant(&ada).await?;
    let dataset = open_dataset(&ada).await?;
    Grant::give(dataset.id, grace.id, GrantRole::Viewer, None).await?;
    let one = json!({ "dataset_id": dataset.id });

    let first = call(&app, &secret, "prepare_upload", one.clone()).await;
    assert!(first["structuredContent"]["page"].is_string(), "{first}");
    assert_eq!(first["structuredContent"]["command"], Value::Null, "{first}");

    version_of(&dataset).await?;
    let correction = call(&app, &secret, "prepare_upload", one.clone()).await;
    let command = format!("geotrove upload FILE --dataset {} --note \"NOTE\"", dataset.id);
    assert_eq!(correction["structuredContent"]["command"], command, "{correction}");

    // An editor sees a file before its release.
    Grant::give(dataset.id, grace.id, GrantRole::Editor, None).await?;
    let beside_an_editor = call(&app, &secret, "prepare_upload", one).await;
    assert_eq!(
        beside_an_editor["structuredContent"]["command"],
        Value::Null,
        "{beside_an_editor}"
    );

    Ok(())
}

#[laravel::test]
async fn a_wrong_dataset_is_refused_with_the_reason(app: Application) -> laravel::Result<()> {
    let secret = assistant(&user().await?).await?;
    for (new, reason) in [
        (json!({ "title": " ", "licence": "CC0" }), "title"),
        (json!({ "title": "x".repeat(256), "licence": "CC0" }), "255"),
        (json!({ "title": "Snow", "licence": "" }), "licence"),
    ] {
        let refused = call(&app, &secret, "create_dataset", new).await;
        assert!(message(&refused).contains(reason), "{refused}");
    }
    // Both at once, so that one more try is enough.
    let refused = call(&app, &secret, "create_dataset", json!({ "title": "", "licence": "" })).await;
    assert!(
        message(&refused).contains("title") && message(&refused).contains("licence"),
        "{refused}"
    );
    assert_eq!(Dataset::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_assistant_edits_what_only_the_owner_can_open(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let secret = assistant(&ada).await?;
    let mut dataset = open_dataset(&ada).await?;
    update!(dataset {
        authors: "Ada".to_owned(),
        source_doi: Some("10.5281/zenodo.1".to_owned()),
    })
    .await?;
    let title = dataset.title.clone();

    let edited = call(
        &app,
        &secret,
        "edit_dataset",
        json!({
            "dataset_id": dataset.id,
            "description": "Measured by hand",
            "keywords": ["snow", "ice"],
            "covers_from": "2024-05-31",
            "source_doi": "",
        }),
    )
    .await;
    assert_eq!(
        edited["structuredContent"]["description"], "Measured by hand",
        "{edited}"
    );

    let dataset = Dataset::find_or_fail(dataset.id).await?;
    assert_eq!(dataset.title, title);
    assert_eq!(dataset.description, "Measured by hand");
    assert_eq!(dataset.keywords, "snow\nice");
    assert_eq!(dataset.authors, "Ada");
    assert_eq!(dataset.covers_from, Some(date(2024, 5, 31)));
    assert_eq!(dataset.source_doi, None);

    let send = json!({ "dataset_id": dataset.id, "title": "Snow", "description": null });
    let edited = call(&app, &secret, "edit_dataset", send).await;
    assert_eq!(
        edited["structuredContent"]["description"], "Measured by hand",
        "{edited}"
    );

    for (wrong, reason) in [
        (json!({}), "at least one"),
        (json!({ "title": "" }), "title"),
        (json!({ "covers_to": "2024-05-30" }), "before it starts"),
        (json!({ "covers_to": "soon" }), "covers to"),
    ] {
        let mut send = wrong;
        send["dataset_id"] = json!(dataset.id);
        let refused = call(&app, &secret, "edit_dataset", send).await;
        assert!(message(&refused).contains(reason), "{refused}");
    }

    Ok(())
}

/// The first check and the change are two moments, and the owner may share the dataset in between.
#[laravel::test]
async fn a_change_that_comes_after_a_share_is_refused(app: Application) -> laravel::Result<()> {
    let (ada, grace) = (user().await?, user().await?);
    let token = tokens::issue(&ada, "Test", Holder::Assistant, true, 30).await?;
    let visitor = Visitor::with_token(ada.clone(), token.token());
    assert!(matches!(visitor.through(), Through::Assistant(_)));
    let id = open_dataset(&ada).await?.id;
    let mut dataset = Dataset::find_or_fail(id).await?;
    let before = dataset.description.clone();
    Grant::give(id, grace.id, GrantRole::Viewer, None).await?;

    let form: Details = serde_json::from_value(json!({ "description": "Copied from elsewhere" }))?;
    let late = details::save(&visitor, &mut dataset, form).await;
    assert_eq!(late.expect_err("shared by now").status(), 404);
    assert_eq!(Dataset::find_or_fail(id).await?.description, before);

    // It may still upload, unless someone else would see the file before its release.
    Grant::give(id, grace.id, GrantRole::Editor, None).await?;
    let files = app.resolve::<LargeFiles>().await;
    let kind = uploads::kind_of(dataset.kind, "snow.tif").expect("a kind");
    let file = uploads::Announced {
        name: "snow.tif",
        size: 4,
        change_note: None,
        needs_release: true,
    };
    let late = uploads::start(&files, &visitor, &dataset, file, kind).await;
    assert_eq!(late.expect_err("shared by now").status(), 404);

    Ok(())
}

#[laravel::test]
async fn new_datasets_have_a_limit_for_each_token(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (busy, other) = (assistant(&ada).await?, assistant(&ada).await?);
    let new = json!({ "title": "Snow", "licence": "CC0" });
    for _ in 0..30 {
        let created = call(&app, &busy, "create_dataset", new.clone()).await;
        assert_ne!(created["isError"], true, "{created}");
    }
    let refused = call(&app, &busy, "create_dataset", new.clone()).await;
    assert!(message(&refused).contains("Try again in"), "{refused}");
    let created = call(&app, &other, "create_dataset", new).await;
    assert_ne!(created["isError"], true, "{created}");

    Ok(())
}
