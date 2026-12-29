//! How much each person may store, whichever way the files come.

mod support;

use std::sync::{Arc, Mutex};

use app::models::{Dataset, DatasetKind, DatasetVersion, Status, User};
use app::services::tokens::Holder;
use laravel::http::client::{self, HttpFake};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{db, queue};
use serde_json::Value;
use support::assistants::token;
use support::{administrator, dataset_of, editor, user, version_of};

async fn limit_to(app: &Application, bytes: u64) {
    app.command(&format!("settings:set storage_limit {bytes}"))
        .await
        .assert_successful();
}

async fn announce(app: &Application, owner: &User, dataset: &Dataset, name: &str, size: u64) -> TestResponse {
    app.post(format!("/datasets/{}/versions", dataset.id))
        // A dataset with a released version asks for the note.
        .json(json!({ "name": name, "size": size, "change_note": "New measurements" }))
        .acting_as(owner)
        .await
}

/// Gives a dataset a version whose original has this size.
async fn stored(dataset: &Dataset, status: Status, size: i64) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    update!(version {
        status: status,
        size_bytes: size
    })
    .await?;
    Ok(version)
}

fn refusal(response: &TestResponse, field: &str) -> String {
    response.assert_unprocessable();
    response.json()["errors"][field][0].as_str().unwrap().to_owned()
}

async fn set_limit(app: &Application, admin: &User, person: &User, gigabytes: Value) -> TestResponse {
    app.put(format!("/admin/accounts/{}/storage-limit", person.id))
        .json(json!({ "gigabytes": gigabytes }))
        .acting_as(admin)
        .await
}

#[laravel::test]
async fn without_a_setting_there_is_no_limit(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    stored(&dataset, Status::Ready, 1_000_000_000_000_000).await?;

    announce(&app, &owner, &dataset_of(&owner).await?, "map.tif", 1_000_000_000)
        .await
        .assert_ok();
    app.get("/datasets")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("storage", json!({ "used": "1000001 GB", "limit": null, "left": null }));

    Ok(())
}

#[laravel::test]
async fn an_upload_that_fits_exactly_is_taken_and_one_byte_more_is_not(app: Application) -> laravel::Result<()> {
    limit_to(&app, 5_000).await;
    let (owner, other) = (user().await?, user().await?);
    stored(&dataset_of(&owner).await?, Status::Ready, 2_000).await?;
    // Someone else's files take nothing away.
    stored(&dataset_of(&other).await?, Status::Ready, 4_000).await?;
    let dataset = dataset_of(&owner).await?;

    let refused = announce(&app, &owner, &dataset, "map.tif", 3_001).await;
    assert_eq!(
        refusal(&refused, "size"),
        "This is 1 byte more than you have room for. Of your 5 KB of storage, 3 KB is left. \
         Unfinished uploads and imports count too. Give up an upload on the page of its dataset."
    );
    assert_eq!(DatasetVersion::query().count().await?, 2);

    announce(&app, &owner, &dataset, "map.tif", 3_000).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn scripts_and_assistants_have_the_same_limit(app: Application) -> laravel::Result<()> {
    limit_to(&app, 1_000).await;
    let owner = user().await?;
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;

    for holder in [Holder::Script, Holder::Assistant] {
        let token = token(&owner, holder).await?;
        let refused = app
            .post(format!("/api/datasets/{}/versions", dataset.id))
            .json(json!({ "name": "map.tif", "size": 1_001 }))
            .token(token.plain_text())
            .await;
        assert!(refusal(&refused, "size").contains("1 KB is left"));
    }

    Ok(())
}

#[laravel::test]
async fn a_collection_of_photos_has_the_same_limit(app: Application) -> laravel::Result<()> {
    limit_to(&app, 1_000).await;
    let owner = user().await?;
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset {
        kind: DatasetKind::Images
    })
    .await?;

    let refused = announce(&app, &owner, &dataset, "walk.zip", 1_001).await;
    refusal(&refused, "size");

    announce(&app, &owner, &dataset, "walk.zip", 400).await.assert_ok();
    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("datasets/collection")
        .equals("uploads.storage.left", "600 bytes")
        .equals("uploads.unfinished.0.name", "walk.zip");

    Ok(())
}

/// A test runs in one transaction, so two uploads cannot race here. What keeps them apart is that each locks the account
/// before it counts.
#[laravel::test]
async fn every_way_in_locks_the_account_before_it_counts(app: Application) -> laravel::Result<()> {
    let (_zenodo, _queue) = (zenodo(), queue::fake());
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let queries = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&queries);
    db::listen(move |query| seen.lock().unwrap().push(query.sql.to_string()));

    for is_import in [false, true] {
        queries.lock().unwrap().clear();
        if is_import {
            import(&app, &owner).await.assert_redirect();
        } else {
            announce(&app, &owner, &dataset, "map.tif", 1).await.assert_ok();
        }

        let queries = queries.lock().unwrap();
        let first = |matches: fn(&str) -> bool| queries.iter().position(|sql| matches(&sql.to_lowercase()));
        let begun = first(|sql| sql.starts_with("begin") || sql.starts_with("savepoint"));
        let locked = first(|sql| sql.contains("\"users\"") && sql.contains("for update"));
        let counted = first(|sql| sql.contains("derived_bytes") && sql.contains("sum("));
        let added = first(|sql| sql.starts_with("insert into \"dataset_versions\""));
        assert!(begun.is_some() && begun < locked, "{queries:#?}");
        assert!(locked < counted && counted < added, "{queries:#?}");
        // An invitation takes the dataset first and then the account. The other way round, both could wait for ever.
        let dataset = first(|sql| sql.contains("from \"datasets\"") && sql.contains("for update"));
        assert!(is_import || (dataset.is_some() && dataset < locked), "{queries:#?}");
    }

    Ok(())
}

#[laravel::test]
async fn what_counts(app: Application) -> laravel::Result<()> {
    limit_to(&app, 10_000).await;

    for (status, counted) in [
        (Status::Uploading, true),
        (Status::Importing, true),
        (Status::Converting, true),
        (Status::Ready, true),
        // The original of a failed conversion stays.
        (Status::Failed, true),
    ] {
        let owner = user().await?;
        let mut version = stored(&dataset_of(&owner).await?, status, 9_000).await?;
        let dataset = dataset_of(&owner).await?;
        let takes = async || announce(&app, &owner, &dataset, "map.tif", 2_000).await.status() == 200;
        assert_eq!(!takes().await, counted, "{status:?}");

        // The archive of a collection is deleted once its photos are stored.
        update!(version {
            original_deleted_at: laravel::now(),
            derived_bytes: (status == Status::Ready).then_some(1_000)
        })
        .await?;
        assert!(takes().await, "{status:?} without its original");
    }

    // Its photos were stored before anyone measured them, so nobody knows better.
    let owner = user().await?;
    let mut unmeasured = stored(&dataset_of(&owner).await?, Status::Ready, 9_000).await?;
    update!(unmeasured {
        original_deleted_at: laravel::now()
    })
    .await?;
    let refused = announce(&app, &owner, &dataset_of(&owner).await?, "map.tif", 2_000).await;
    assert!(refusal(&refused, "size").contains("1 KB is left"));

    let owner = user().await?;
    let mut withdrawn = stored(&dataset_of(&owner).await?, Status::Ready, 1_000).await?;
    update!(withdrawn {
        withdrawn_at: laravel::now(),
        derived_bytes: 8_000
    })
    .await?;
    let dataset = dataset_of(&owner).await?;
    let refused = announce(&app, &owner, &dataset, "map.tif", 2_000).await;
    assert!(refusal(&refused, "size").contains("1 KB is left"));

    Ok(())
}

#[laravel::test]
async fn a_deleted_dataset_makes_room(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    limit_to(&app, 1_000).await;
    let owner = user().await?;
    let full = dataset_of(&owner).await?;
    stored(&full, Status::Ready, 1_000).await?;
    let dataset = dataset_of(&owner).await?;
    refusal(&announce(&app, &owner, &dataset, "map.tif", 1).await, "size");

    app::services::deletions::delete(&full).await?;

    announce(&app, &owner, &dataset, "map.tif", 1_000).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_part_cannot_bring_more_than_was_announced(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    announce(&app, &owner, &dataset, "map.tif", 5).await.assert_ok();
    let version = DatasetVersion::query().first_or_fail().await?;
    let put = async |body: &'static [u8]| {
        app.put(format!("/versions/{}/parts/1", version.id))
            .header("accept", "application/json")
            .header("content-length", body.len().to_string())
            .body(body.to_vec())
            .acting_as(&owner)
            .await
    };

    assert_eq!(put(b"hello!").await.status(), 413);
    put(b"hello").await.assert_no_content();

    Ok(())
}

const PAGE: &str = "/imports/zenodo";

/// A record with a map of 3,000 bytes, an attachment of 1,500, and a file that is too large to import.
fn zenodo() -> HttpFake {
    let file = |name: &str, size: u64| json!({ "key": name, "size": size, "checksum": format!("md5:{:032}", 0) });
    let record = json!({
        "id": 1,
        "metadata": { "title": "Snow depth", "creators": [{ "name": "Lovelace, Ada" }] },
        "files": [file("snow.tif", 3_000), file("methods.pdf", 1_500), file("large.zip", 2_000_000_000)],
    });
    client::fake()
        .with("https://zenodo.org/api/records/1", client::response().json(record))
        .prevent_stray_requests()
}

async fn import(app: &Application, person: &User) -> TestResponse {
    app.post(PAGE)
        .json(json!({ "record": 1, "file": "snow.tif" }))
        .acting_as(person)
        .await
}

#[laravel::test]
async fn an_import_needs_room_for_all_of_its_files(app: Application) -> laravel::Result<()> {
    let (_zenodo, queue) = (zenodo(), queue::fake());
    let person = user().await?;
    let shown = async || {
        app.get(format!("{PAGE}?record=10.5281%2Fzenodo.1"))
            .acting_as(&person)
            .await
            .assert_inertia()
    };

    limit_to(&app, 4_499).await;
    let message = refusal(&import(&app, &person).await, "file");
    assert!(
        message.starts_with("This is 1 byte more than you have room for."),
        "{message}"
    );
    // Known before anyone presses the button.
    shown().await.equals("no_room", message);
    assert_eq!(Dataset::query().count().await?, 0);
    queue.assert_nothing_pushed();

    limit_to(&app, 4_500).await;
    shown().await.equals("no_room", Value::Null);
    import(&app, &person).await.assert_redirect();

    // It runs still, and counts already.
    let dataset = Dataset::query().first_or_fail().await?;
    let refused = announce(&app, &person, &dataset, "map.tif", 1).await;
    assert!(refusal(&refused, "size").contains("0 bytes is left"));

    Ok(())
}

#[laravel::test]
async fn a_failed_import_gives_its_room_back(app: Application) -> laravel::Result<()> {
    let (_zenodo, _queue) = (zenodo(), queue::fake());
    limit_to(&app, 4_500).await;
    let person = user().await?;
    import(&app, &person).await.assert_redirect();
    let mut version = DatasetVersion::query().first_or_fail().await?;
    update!(version { status: Status::Failed }).await?;

    let dataset = dataset_of(&person).await?;
    announce(&app, &person, &dataset, "map.tif", 4_500).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_owner_sees_how_much_is_left(app: Application) -> laravel::Result<()> {
    limit_to(&app, 5_000).await;
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    stored(&dataset, Status::Ready, 1_000).await?;
    stored(&dataset_of(&owner).await?, Status::Uploading, 500).await?;
    let colleague = user().await?;
    support::grant(&dataset, &colleague, None).await?;

    let expected = json!({ "used": "1.5 KB", "limit": "5 KB", "left": "3.5 KB" });
    let page = format!("/datasets/{}", dataset.id);
    for (address, prop) in [("/datasets", "storage"), (&page, "uploads.storage"), (PAGE, "storage")] {
        app.get(address)
            .acting_as(&owner)
            .await
            .assert_inertia()
            .equals(prop, expected.clone());
    }
    // What the owner stores elsewhere is not for others.
    app.get(&page)
        .acting_as(&colleague)
        .await
        .assert_inertia()
        .equals("uploads.storage", Value::Null);

    Ok(())
}

#[laravel::test]
async fn the_owner_finds_unfinished_uploads_and_makes_room(app: Application) -> laravel::Result<()> {
    limit_to(&app, 5_000).await;
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    support::grant(&dataset, &colleague, None).await?;
    announce(&app, &owner, &dataset, "left.tif", 4_000).await.assert_ok();
    let left = DatasetVersion::query().first_or_fail().await?;
    // Also beside a newer version that is ready.
    let mut newer = version_of(&dataset_of(&owner).await?).await?;
    update!(newer {
        dataset_id: dataset.id,
        number: 2
    })
    .await?;

    let page = format!("/datasets/{}", dataset.id);
    let listed = async |person: &User| {
        let shown = app.get(&page).acting_as(person).await.assert_inertia();
        shown.page().props["uploads"]["unfinished"].clone()
    };
    assert_eq!(
        listed(&owner).await,
        json!([{ "id": left.id, "name": "left.tif", "size": "4 KB" }])
    );
    assert_eq!(listed(&colleague).await, json!([]));
    refusal(&announce(&app, &owner, &dataset, "map.tif", 2_000).await, "size");

    app.delete(format!("/versions/{}/upload", left.id))
        .header("accept", "application/json")
        .acting_as(&owner)
        .await
        .assert_no_content();

    assert_eq!(listed(&owner).await, json!([]));
    announce(&app, &owner, &dataset, "map.tif", 2_000).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_editor_uses_the_owners_storage_without_seeing_how_much(app: Application) -> laravel::Result<()> {
    limit_to(&app, 5_000).await;
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    editor(&dataset, &person, None).await?;
    announce(&app, &person, &dataset, "left.tif", 4_000).await.assert_ok();

    // Of their own storage nothing is taken.
    announce(&app, &person, &dataset_of(&person).await?, "map.tif", 5_000)
        .await
        .assert_ok();
    let refused = announce(&app, &person, &dataset, "map.tif", 2_000).await;
    assert_eq!(
        refusal(&refused, "size"),
        "The owner of this dataset has no room for this file. Ask them to make some."
    );
    let refused = announce(&app, &owner, &dataset, "map.tif", 2_000).await;
    assert!(refusal(&refused, "size").contains("1 KB is left"));

    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&person)
        .await
        .assert_inertia()
        .equals("uploads.storage", Value::Null)
        .equals("uploads.unfinished.0.name", "left.tif");

    Ok(())
}

#[laravel::test]
async fn an_administrator_gives_one_account_another_limit(app: Application) -> laravel::Result<()> {
    limit_to(&app, 1_000_000_000).await;
    let (admin, person, other) = (administrator().await?, user().await?, user().await?);
    let (dataset, of_other) = (dataset_of(&person).await?, dataset_of(&other).await?);
    stored(&dataset, Status::Ready, 1_000_000_000).await?;
    stored(&of_other, Status::Ready, 1_000_000_000).await?;
    let takes = async |person: &User, dataset: &Dataset| {
        announce(&app, person, dataset, "map.tif", 500_000_000).await.status() == 200
    };
    let listed = async |limit: &str, own_limit: Value| {
        app.get(format!("/admin/accounts?search={}", person.email))
            .acting_as(&admin)
            .await
            .assert_inertia()
            .equals("usual_limit", "1 GB")
            .equals("users.data.0.limit", limit)
            .equals("users.data.0.own_limit", own_limit);
    };
    listed("1 GB", Value::Null).await;

    set_limit(&app, &admin, &person, json!(1.5)).await.assert_redirect();
    listed("1.5 GB", json!(1.5)).await;
    assert!(takes(&person, &dataset).await);
    assert!(!takes(&other, &of_other).await);

    // Nothing may be added, and what is there stays.
    set_limit(&app, &admin, &person, json!(0)).await.assert_redirect();
    listed("0 bytes", json!(0.0)).await;
    assert!(!takes(&person, &dataset).await);

    set_limit(&app, &admin, &person, Value::Null).await.assert_redirect();
    listed("1 GB", Value::Null).await;

    Ok(())
}

#[laravel::test]
async fn one_account_can_have_a_limit_while_others_have_none(app: Application) -> laravel::Result<()> {
    let (admin, person) = (administrator().await?, user().await?);
    let dataset = dataset_of(&person).await?;

    set_limit(&app, &admin, &person, json!(0.000001))
        .await
        .assert_redirect();

    let refused = announce(&app, &person, &dataset, "map.tif", 1_001).await;
    assert!(refusal(&refused, "size").contains("Of your 1 KB of storage"));

    Ok(())
}

#[laravel::test]
async fn a_limit_that_cannot_work_is_refused(app: Application) -> laravel::Result<()> {
    let (admin, person) = (administrator().await?, user().await?);

    for wrong in [json!(-1), json!("much"), json!(1_000_001), json!("NaN"), json!("inf")] {
        let answer = set_limit(&app, &admin, &person, wrong.clone()).await;
        assert_eq!(answer.status(), 422, "{wrong}");
    }
    assert_eq!(User::find_or_fail(person.id).await?.storage_limit, None);

    app.put("/admin/accounts/999999999/storage-limit")
        .json(json!({ "gigabytes": 1 }))
        .acting_as(&admin)
        .await
        .assert_not_found();
    set_limit(&app, &person, &person, json!(1)).await.assert_not_found();

    Ok(())
}
