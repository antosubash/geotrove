//! What a script or an assistant gets from the API. `access_matrix.rs` tests who may use it.
mod support;

use app::models::{AccessLog, Action, Dataset, DatasetKind, DatasetVersion, Grant, Status, User, Way};
use app::services::tokens::{self, Holder};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::assistants::token;
use support::{dataset_of, delete_original, grant, user, version_of};

async fn secret(user: &User, holder: Holder) -> laravel::Result<String> {
    Ok(token(user, holder).await?.plain_text().to_owned())
}

#[laravel::test]
async fn a_script_creates_uploads_shares_and_downloads(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (ada, ben) = (user().await?, user().await?);
    let script = secret(&ada, Holder::Script).await?;
    let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../AGENTS.md"))?;

    let created = app
        .post("/api/datasets")
        .token(&script)
        .json(json!({ "title": "Snow depth", "licence": "CC BY 4.0" }))
        .await;
    created.assert_created();
    let id = created.json()["id"].as_str().expect("an id").to_owned();
    let dataset = format!("/api/datasets/{id}");

    let upload = app
        .post(format!("{dataset}/versions"))
        .token(&script)
        .json(json!({ "name": "snow.tif", "size": file.len() }))
        .await;
    upload.assert_ok();
    let version = upload.json()["version_id"].as_str().expect("an id").to_owned();
    let version_url = format!("/api/versions/{version}");
    app.put(format!("{version_url}/parts/1"))
        .token(&script)
        .header("content-length", file.len().to_string())
        .body(file.clone())
        .await
        .assert_no_content();
    app.get(format!("{version_url}/parts"))
        .token(&script)
        .await
        .assert_ok()
        .assert_json(json!([{ "number": 1, "size": file.len() }]));
    app.post(format!("{version_url}/complete"))
        .token(&script)
        .await
        .assert_no_content();
    let status = app.get(&version_url).token(&script).await;
    assert_eq!(status.json()["status"], "converting");
    assert_eq!(status.json()["name"], "snow.tif");

    // What the worker would do.
    let mut stored = DatasetVersion::query().first_or_fail().await?;
    update!(stored {
        status: Status::Ready,
        released_at: laravel::now(),
    })
    .await?;

    let shared = app
        .post(format!("{dataset}/grants"))
        .token(&script)
        .json(json!({ "email": ben.email }))
        .await;
    shared.assert_ok();
    assert_eq!(shared.json()[0]["email"], json!(ben.email));

    let reader = secret(&ben, Holder::Script).await?;
    let list = app.get("/api/datasets").token(&reader).await;
    assert_eq!(list.json()["total"], 1);
    assert_eq!(list.json()["data"][0]["id"], json!(id));
    let shown = app.get(&dataset).token(&reader).await.json();
    assert_eq!(shown["version"]["id"], json!(version));
    assert_eq!(
        (&shown["can_edit"], &shown["can_share"]),
        (&json!(false), &json!(false))
    );

    // In two pieces, as after a break.
    let download = format!("{version_url}/download");
    let mut received = Vec::new();
    for range in ["bytes=0-99", "bytes=100-"] {
        let piece = app.get(&download).token(&reader).header("range", range).await;
        assert_eq!(piece.status(), 206);
        received.extend_from_slice(piece.text().as_bytes());
    }
    assert!(received == file);
    let log = AccessLog::query()
        .filter(AccessLog::action.eq(Action::Download))
        .first_or_fail()
        .await?;
    assert_eq!((log.user_id, log.through), (Some(ben.id), Way::Script));
    assert!(log.token_id.is_some());

    let grant = &shared.json()[0]["id"];
    app.delete(format!("{dataset}/grants/{grant}"))
        .token(&script)
        .await
        .assert_no_content();
    app.get(&download).token(&reader).await.assert_not_found();

    delete_original(&stored).await
}

#[laravel::test]
async fn an_edit_changes_only_what_is_sent(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = secret(&ada, Holder::Script).await?;
    let id = dataset_of(&ada).await?.id;
    let edit = async |body: Value| app.patch(format!("/api/datasets/{id}")).token(&script).json(body).await;

    let first = edit(json!({
        "keywords": ["snow", "Snow", "climate"],
        "authors": "Ada\nBen",
        "covers_from": "2020-01-01",
        "covers_to": "2021-01-01",
        "source_doi": "https://doi.org/10.5281/zenodo.9",
        "source_url": "https://example.org",
    }))
    .await;
    first.assert_ok();
    let before = first.json();
    assert_eq!(before["title"], "Snow depth");
    assert_eq!(before["keywords"], json!(["snow", "climate"]));
    assert_eq!(before["authors"], json!(["Ada", "Ben"]));

    let mut expected = before.clone();
    expected["title"] = json!("Ice depth");
    assert_eq!(edit(json!({ "title": "Ice depth" })).await.json(), expected);
    assert_eq!(edit(json!({})).await.json(), expected);

    for wrong in [
        json!({ "title": "" }),
        json!({ "title": null }),
        json!({ "licence": "" }),
        json!({ "keywords": (0..21).map(|n| n.to_string()).collect::<Vec<_>>() }),
        json!({ "keywords": ["a".repeat(101)] }),
        json!({ "authors": ["a\u{0}b"] }),
        json!({ "authors": [1] }),
        // It would end before the start that is stored.
        json!({ "covers_to": "2019-01-01" }),
        json!({ "covers_from": "2022-01-01" }),
    ] {
        assert_eq!(edit(wrong.clone()).await.status(), 422, "{wrong}");
    }
    assert_eq!(edit(json!({})).await.json(), expected);

    let emptied = edit(json!({ "keywords": [], "authors": null, "covers_from": null, "source_doi": "" })).await;
    assert_eq!(emptied.json()["keywords"], json!([]));
    assert_eq!(emptied.json()["authors"], json!([]));
    assert_eq!(emptied.json()["covers_from"], json!(null));
    assert_eq!(emptied.json()["source_doi"], json!(null));
    assert_eq!(emptied.json()["source_url"], "https://example.org");

    Ok(())
}

#[laravel::test]
async fn an_assistant_learns_only_the_status_of_its_upload(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let assistant = secret(&ada, Holder::Assistant).await?;
    let created = app
        .post("/api/datasets")
        .token(&assistant)
        .json(json!({ "title": "Snow depth", "licence": "CC BY 4.0" }))
        .await;
    created.assert_created();
    let mut dataset = Dataset::query().first_or_fail().await?;
    assert_eq!(created.json(), json!({ "id": dataset.id }));
    assert!(!dataset.open_to_assistants);

    let mut version = version_of(&dataset).await?;
    update!(version {
        status: Status::Failed,
        failure_reason: Some("Band 7 is called secret".to_owned())
    })
    .await?;
    let url = format!("/api/versions/{}", version.id);
    app.get(&url)
        .token(&assistant)
        .await
        .assert_ok()
        .assert_json(json!({ "id": version.id, "status": "failed" }));
    let list = app.get("/api/datasets").token(&assistant).await;
    assert_eq!(list.json()["total"], 0);

    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let shown = app.get(&url).token(&assistant).await;
    assert_eq!(shown.json()["failure_reason"], "Band 7 is called secret");

    Ok(())
}

#[laravel::test]
async fn an_assistant_never_learns_who_else_has_access(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let mut dataset = dataset_of(&ada).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    grant(&dataset, &ben, None).await?;
    let assistant = secret(&ada, Holder::Assistant).await?;

    let url = format!("/api/datasets/{}", dataset.id);
    let shown = app.get(&url).token(&assistant).await;
    shown.assert_ok();
    assert_eq!(shown.json()["can_edit"], false);
    assert!(!shown.text().contains(&ben.email));
    app.get(format!("{url}/grants"))
        .token(&assistant)
        .await
        .assert_not_found();
    app.post(format!("{url}/grants"))
        .token(&assistant)
        .json(json!({ "email": user().await?.email }))
        .await
        .assert_forbidden();
    assert_eq!(Grant::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn each_token_has_its_own_limit(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (busy, other) = (secret(&ada, Holder::Script).await?, secret(&ada, Holder::Script).await?);
    // More than 600, because the limit fills up again while the test runs.
    let mut answers = Vec::new();
    while answers.last() != Some(&429) && answers.len() < 3000 {
        answers.push(app.get("/api/datasets").token(&busy).await.status().as_u16());
    }
    assert_eq!(answers.pop(), Some(429));
    assert!(answers.len() >= 600 && answers.iter().all(|status| *status == 200));
    app.get("/api/datasets").token(&other).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn long_lists_come_in_pages(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = secret(&ada, Holder::Script).await?;
    for number in 0..51 {
        create!(Dataset {
            owner_id: ada.id,
            title: format!("Dataset {number}"),
            description: "",
            licence: "CC0",
        })
        .await?;
    }

    let first = app.get("/api/datasets").token(&script).await.json();
    let second = app.get("/api/datasets?page=2").token(&script).await.json();
    assert_eq!(first["data"].as_array().map(Vec::len), Some(50));
    assert_eq!(second["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(second["data"][0]["title"], "Dataset 0");
    assert_eq!(second["next_page_url"], json!(null));

    Ok(())
}

/// The answer tells whether an address has an account, so nobody may try many of them.
#[laravel::test]
async fn sharing_has_one_limit_for_all_tokens_and_the_page(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let id = dataset_of(&ada).await?.id;
    let form = json!({ "email": "nobody@example.org" });
    let (first, second) = (secret(&ada, Holder::Script).await?, secret(&ada, Holder::Script).await?);
    let url = format!("/api/datasets/{id}/grants");
    // An attempt would come back after 3 seconds, which a slow machine takes.
    app.freeze_time();

    for token in [&first, &second] {
        for _ in 0..10 {
            assert_eq!(app.post(&url).token(token).json(&form).await.status(), 422);
        }
    }
    app.post(&url)
        .token(&second)
        .json(&form)
        .await
        .assert_status(429)
        // The limit of the token, which has plenty left, must not hide this one.
        .assert_header("x-ratelimit-limit", "20")
        .assert_header("x-ratelimit-remaining", "0");
    let page = app
        .post(format!("/datasets/{id}/grants"))
        .json(&form)
        .acting_as(&ada)
        .await;
    assert_eq!(page.status(), 429);

    Ok(())
}

#[laravel::test]
async fn a_token_that_only_reads_is_told_so(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let url = format!("/api/datasets/{}", dataset_of(&ada).await?.id);
    for may_write in [false, true] {
        let token = tokens::issue(&ada, "Test", Holder::Script, may_write, 1).await?;
        let shown = app.get(&url).token(token.plain_text()).await.json();
        assert_eq!(
            (&shown["can_edit"], &shown["can_share"]),
            (&json!(may_write), &json!(may_write))
        );
    }

    Ok(())
}

#[laravel::test]
async fn a_withdrawn_version_is_only_announced(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let dataset = dataset_of(&ada).await?;
    grant(&dataset, &ben, None).await?;
    let mut version = version_of(&dataset).await?;
    let address = format!("/api/datasets/{}", dataset.id);
    let reader = secret(&ben, Holder::Script).await?;

    let before = app.get(&address).token(&reader).await.json();
    assert_eq!(before["version"]["id"], json!(version.id));
    assert_eq!(before["withdrawn"], Value::Null);

    update!(version {
        withdrawn_at: laravel::now(),
        withdrawn_reason: "Wrong unit"
    })
    .await?;

    let after = app.get(&address).token(&reader).await.json();
    assert_eq!(after["version"], Value::Null);
    assert_eq!(after["withdrawn"]["reason"], "Wrong unit");

    let owner = secret(&ada, Holder::Script).await?;
    let owned = app.get(&address).token(&owner).await.json();
    assert_eq!(owned["version"]["id"], json!(version.id));
    assert_eq!(owned["withdrawn"]["reason"], "Wrong unit");

    Ok(())
}

#[laravel::test]
async fn a_script_creates_a_collection_and_an_assistant_does_not(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (script, assistant) = (
        secret(&ada, Holder::Script).await?,
        secret(&ada, Holder::Assistant).await?,
    );
    let create = async |token: &str, licence: &str, rights_confirmed: bool| {
        app.post("/api/datasets")
            .token(token)
            .json(json!({
                "title": "Street trees",
                "licence": licence,
                "kind": "images",
                "rights_confirmed": rights_confirmed,
            }))
            .await
    };

    create(&script, "CC-BY-4.0", false).await.assert_unprocessable();
    create(&script, "Mine", true).await.assert_unprocessable();
    // Only a person can say that the photos may be uploaded.
    create(&assistant, "CC-BY-4.0", true).await.assert_unprocessable();
    assert_eq!(Dataset::query().count().await?, 0);

    create(&script, "CC-BY-4.0", true).await.assert_created();
    let dataset = Dataset::query().first_or_fail().await?;
    assert_eq!(dataset.kind, DatasetKind::Images);
    assert!(dataset.rights_confirmed_at.is_some());

    // The licence is only changed when it is sent, and then has to be one from the list.
    let url = format!("/api/datasets/{}", dataset.id);
    let change = async |change: Value| app.patch(&url).token(&script).json(change).await;
    change(json!({ "licence": "Mine" })).await.assert_unprocessable();
    change(json!({ "title": "Trees" })).await.assert_ok();
    let dataset = Dataset::find_or_fail(dataset.id).await?;
    assert_eq!(
        (dataset.title.as_str(), dataset.licence.as_str()),
        ("Trees", "CC-BY-4.0")
    );
    Ok(())
}
