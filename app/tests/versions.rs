//! Corrected files: when others get them, and what stays of the earlier ones. `access_matrix.rs` tries every route on
//! a version that waits for its release.

mod support;

use std::fs;
use std::path::Path;

use app::models::{AgreedAccess, Dataset, DatasetKind, DatasetVersion, Status, User};
use app::policies::Visitor;
use app::services::tokens::Holder;
use app::services::versions;
use laravel::model::update;
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use support::assistants::token;
use support::converter::{Converter, fresh, give, send, work};
use support::{People, dataset_of, delete_original, grant, people, user, version_of, version_with};

const TIFF: &str = "../tests/data/elevation-float32.tif";
const OTHER_TIFF: &str = "../tests/data/landcover-classes-uint8.tif";

fn succeed(folder: &Path) -> bool {
    fs::write(folder.join("work/raster.tif"), "a map").unwrap();
    give(
        folder,
        &json!({"ok": true, "meta": {
            "bands": 1, "dtype": "float32", "nodata": "NaN", "alpha": false, "min": 1.5, "max": 9.0,
            "minzoom": 3, "maxzoom": 9, "bounds": [10.0, 45.0, 16.0, 48.0],
            "source": {"crs": "EPSG:4326", "bands": 1, "width": 6, "height": 3, "pixel_size": [1.0, 1.0]},
        }}),
    )
}

/// The next version of the dataset, whose file has just arrived.
async fn arrived(app: &Application, dataset: &Dataset, file: &str) -> laravel::Result<DatasetVersion> {
    let mut version = version_with(app, dataset, "snow.tif", Path::new(file)).await?;
    update!(version {
        status: Status::Converting,
        released_at: None,
    })
    .await?;

    Ok(version)
}

/// The same, converted.
async fn converted(app: &Application, dataset: &Dataset, file: &str) -> laravel::Result<DatasetVersion> {
    let version = arrived(app, dataset, file).await?;
    convert(app, &version).await
}

async fn convert(app: &Application, version: &DatasetVersion) -> laravel::Result<DatasetVersion> {
    send(version).await?;
    work(app).await;
    let version = fresh(version).await?;
    assert_eq!(version.status, Status::Ready);

    Ok(version)
}

async fn release(app: &Application, person: &User, version: &DatasetVersion) -> TestResponse {
    app.post(format!("/versions/{}/release", version.id))
        .acting_as(person)
        .await
}

async fn download(app: &Application, person: &User, version: &DatasetVersion) -> TestResponse {
    app.get(format!("/versions/{}/download", version.id))
        .acting_as(person)
        .await
}

/// The file that the page of the dataset offers.
async fn offered(app: &Application, person: &User, dataset: &Dataset) -> Value {
    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(person)
        .await
        .assert_inertia()
        .page()
        .props["file"]["ready"]["id"]
        .clone()
}

async fn announce(app: &Application, person: &User, dataset: &Dataset, body: &Value) -> TestResponse {
    app.post(format!("/datasets/{}/versions", dataset.id))
        .json(body)
        .acting_as(person)
        .await
}

#[laravel::test]
async fn a_correction_waits_until_it_is_released_and_changes_nothing_of_the_first_file() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let People {
            dataset,
            owner,
            colleague,
            ..
        } = &people().await?;
        let first = converted(&app, dataset, TIFF).await?;
        assert!(first.released_at.is_some());
        let second = converted(&app, dataset, OTHER_TIFF).await?;
        assert_eq!(second.released_at, None);

        for person in [owner, colleague] {
            assert_eq!(offered(&app, person, dataset).await, json!(first.id));
        }
        download(&app, colleague, &second).await.assert_not_found();
        download(&app, owner, &second).await.assert_ok();
        release(&app, colleague, &second).await.assert_not_found();

        release(&app, owner, &second).await.assert_redirect_to("/");
        for person in [owner, colleague] {
            assert_eq!(offered(&app, person, dataset).await, json!(second.id));
        }
        for (version, file) in [(&first, TIFF), (&second, OTHER_TIFF)] {
            let answer = download(&app, colleague, version).await;
            let bytes = fs::read(file)?;
            assert!(answer.assert_ok().bytes()[..] == bytes[..]);
            let sum: String = Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(fresh(version).await?.checksum, Some(sum));
        }
        let unchanged = fresh(&first).await?;
        assert_eq!(
            (unchanged.released_at, unchanged.updated_at),
            (first.released_at, first.updated_at)
        );

        delete_original(&first).await?;
        delete_original(&second).await
    })
    .await
}

#[laravel::test]
async fn after_a_damaged_first_upload_the_second_is_released_at_once() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let dataset = dataset_of(&owner).await?;
        let mut first = arrived(&app, &dataset, TIFF).await?;
        update!(first { status: Status::Failed }).await?;

        let second = converted(&app, &dataset, TIFF).await?;
        assert!(second.released_at.is_some());
        assert_eq!(offered(&app, &owner, &dataset).await, json!(second.id));

        delete_original(&first).await?;
        delete_original(&second).await
    })
    .await
}

#[laravel::test]
async fn others_do_not_learn_of_a_file_on_its_way(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let first = support::version_of(dataset).await?;
    let mut second = support::version_of(&dataset_of(owner).await?).await?;
    let shown = async || -> laravel::Result<Value> {
        let token = token(colleague, Holder::Script).await?;
        let url = format!("/api/datasets/{}", dataset.id);
        Ok(app.get(url).token(token.plain_text()).await.assert_ok().json())
    };
    let alone = shown().await?;
    for status in [
        Status::Importing,
        Status::Uploading,
        Status::Converting,
        Status::Failed,
        Status::Ready,
    ] {
        update!(second {
            dataset_id: dataset.id,
            number: 2,
            status: status,
            original_name: "secret-name.tif",
            change_note: Some("The height was in feet".to_owned()),
            released_at: None,
        })
        .await?;

        assert_eq!(shown().await?, alone, "{status:?}");
        assert_eq!(offered(&app, colleague, dataset).await, json!(first.id), "{status:?}");
        let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(colleague).await;
        for secret in ["secret-name.tif", "in feet", &second.id.to_string()] {
            assert!(!page.text().contains(secret), "{status:?}: {secret}");
        }
        for address in ["download", "style", "raster/0/0/0", "vector/0/0/0", "parts"] {
            app.get(format!("/versions/{}/{address}", second.id))
                .acting_as(colleague)
                .await
                .assert_not_found();
        }
    }
    Ok(())
}

#[laravel::test]
async fn only_a_version_that_can_be_shown_is_released(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut version = support::version_of(&people.dataset).await?;
    let owner = &people.owner;

    for status in [Status::Importing, Status::Uploading, Status::Converting, Status::Failed] {
        update!(version {
            status: status,
            released_at: None
        })
        .await?;
        assert_eq!(release(&app, owner, &version).await.status(), 409, "{status:?}");
    }
    update!(version {
        status: Status::Ready,
        withdrawn_at: laravel::now()
    })
    .await?;
    assert_eq!(release(&app, owner, &version).await.status(), 409);
    assert_eq!(fresh(&version).await?.released_at, None);

    update!(version { withdrawn_at: None }).await?;
    release(&app, owner, &version).await.assert_redirect_to("/");
    let released = fresh(&version).await?.released_at;
    assert!(released.is_some());

    // People may have cited it by this date.
    app.travel(1.days());
    release(&app, owner, &version).await.assert_redirect_to("/");
    assert_eq!(fresh(&version).await?.released_at, released);
    Ok(())
}

#[laravel::test]
async fn a_script_can_release_a_version(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut version = support::version_of(&people.dataset).await?;
    update!(version { released_at: None }).await?;
    let token = token(&people.owner, Holder::Script).await?;

    let answer = app
        .post(format!("/api/versions/{}/release", version.id))
        .token(token.plain_text())
        .await;
    answer.assert_ok();
    assert_eq!(answer.json()["id"], json!(version.id));
    assert!(answer.json()["released_at"].is_string());
    assert!(fresh(&version).await?.released_at.is_some());
    Ok(())
}

#[laravel::test]
async fn a_correction_says_what_has_changed(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let file = json!({ "name": "snow.tif", "size": 5 });

    // Nobody has seen a file yet, so there is nothing to compare this one with.
    announce(&app, &owner, &dataset, &file).await.assert_ok();
    let mut first = DatasetVersion::query().first_or_fail().await?;
    update!(first {
        status: Status::Ready,
        released_at: laravel::now()
    })
    .await?;

    let refused = announce(&app, &owner, &dataset, &file).await;
    refused.assert_status(422);
    assert_eq!(
        refused.json()["errors"]["change_note"][0],
        "Say what has changed since the last version."
    );
    for wrong in [json!("  "), json!("x".repeat(1001)), json!("a\0b")] {
        let body = json!({ "name": "snow.tif", "size": 5, "change_note": wrong });
        announce(&app, &owner, &dataset, &body).await.assert_status(422);
    }
    let body = json!({ "name": "snow.tif", "size": 5, "change_note": "The height was in feet" });
    announce(&app, &owner, &dataset, &body).await.assert_ok();
    let second = DatasetVersion::query()
        .filter(DatasetVersion::number.eq(2))
        .first_or_fail()
        .await?;
    assert_eq!(second.change_note.as_deref(), Some("The height was in feet"));
    assert!(!second.needs_release);
    Ok(())
}

#[laravel::test]
async fn a_first_file_from_an_assistant_waits_if_others_can_find_the_dataset() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let (owner, colleague) = (user().await?, user().await?);
        let token = token(&owner, Holder::Assistant).await?;
        for is_shared in [false, true] {
            let mut dataset = dataset_of(&owner).await?;
            update!(dataset {
                created_through: Some(token.token().id)
            })
            .await?;
            app.post(format!("/api/datasets/{}/versions", dataset.id))
                .token(token.plain_text())
                .json(json!({ "name": "snow.tif", "size": fs::metadata(TIFF)?.len() }))
                .await
                .assert_ok();
            let mut version = DatasetVersion::query()
                .filter(DatasetVersion::dataset_id.eq(dataset.id))
                .first_or_fail()
                .await?;
            assert!(version.needs_release);
            app.resolve::<app::services::large_files::LargeFiles>()
                .await
                .store_file(&version.original_key, Path::new(TIFF))
                .await?;
            update!(version {
                status: Status::Converting
            })
            .await?;
            // Shared while the file was on its way.
            if is_shared {
                grant(&dataset, &colleague, None).await?;
            }

            let version = convert(&app, &version).await?;
            assert_eq!(version.released_at.is_none(), is_shared);
            if is_shared {
                assert_eq!(offered(&app, &colleague, &dataset).await, Value::Null);
                release(&app, &owner, &version).await.assert_redirect_to("/");
                assert_eq!(offered(&app, &colleague, &dataset).await, json!(version.id));
            }
            delete_original(&version).await?;
        }
        Ok(())
    })
    .await
}

/// Everyone can read the dataset, and so can assistants. The new file is not public yet.
#[laravel::test]
async fn an_assistant_uploads_a_correction_that_a_person_releases() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let (owner, colleague) = (user().await?, user().await?);
        let mut dataset = dataset_of(&owner).await?;
        let first = converted(&app, &dataset, TIFF).await?;
        update!(dataset {
            agreed_access: Some(AgreedAccess::Public)
        })
        .await?;
        let token = token(&owner, Holder::Assistant).await?;
        let status = async |version: &DatasetVersion| -> Value {
            app.get(format!("/api/versions/{}", version.id))
                .token(token.plain_text())
                .await
                .assert_ok()
                .json()
        };

        app.post(format!("/api/datasets/{}/versions", dataset.id))
            .token(token.plain_text())
            .json(json!({ "name": "snow.tif", "size": fs::metadata(TIFF)?.len(), "change_note": "New heights" }))
            .await
            .assert_ok();
        let mut second = DatasetVersion::query()
            .filter(DatasetVersion::number.eq(2))
            .first_or_fail()
            .await?;
        app.resolve::<app::services::large_files::LargeFiles>()
            .await
            .store_file(&second.original_key, Path::new(TIFF))
            .await?;
        update!(second {
            status: Status::Converting
        })
        .await?;
        let second = convert(&app, &second).await?;

        assert!(second.released_at.is_none());
        assert_eq!(offered(&app, &colleague, &dataset).await, json!(first.id));
        app.post(format!("/api/versions/{}/release", second.id))
            .token(token.plain_text())
            .await
            .assert_not_found();
        assert_eq!(
            status(&second).await,
            json!({ "id": second.id, "status": "ready" }),
            "it learns nothing about a file that the owner has not opened to it"
        );

        release(&app, &owner, &second).await.assert_redirect_to("/");
        assert_eq!(offered(&app, &colleague, &dataset).await, json!(second.id));
        assert_eq!(status(&second).await["name"], "snow.tif");
        for version in [&first, &second] {
            delete_original(version).await?;
        }
        Ok(())
    })
    .await
}

#[laravel::test]
async fn an_assistant_sends_no_photos_to_a_collection_that_others_can_find(app: Application) -> laravel::Result<()> {
    let _app = app;
    let (owner, colleague) = (user().await?, user().await?);
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    grant(&dataset, &colleague, None).await?;
    let assistant = Visitor::with_token(owner.clone(), token(&owner, Holder::Assistant).await?.token());
    Dataset::filled_or_404(&assistant, dataset.id).await?;

    update!(dataset {
        kind: DatasetKind::Images
    })
    .await?;
    let refused = Dataset::filled_or_404(&assistant, dataset.id).await;
    assert_eq!(refused.expect_err("photos").status(), 404);

    Ok(())
}

#[laravel::test]
async fn a_file_that_an_assistant_sends_is_marked_whoever_announced_it(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let owner = user().await?;
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    announce(&app, &owner, &dataset, &json!({ "name": "snow.tif", "size": 4 }))
        .await
        .assert_ok();
    let version = DatasetVersion::query().first_or_fail().await?;

    for (holder, is_marked) in [(Holder::Script, false), (Holder::Assistant, true)] {
        app.put(format!("/api/versions/{}/parts/1", version.id))
            .token(token(&owner, holder).await?.plain_text())
            .header("content-length", "4")
            .body("part")
            .await
            .assert_no_content();
        assert_eq!(fresh(&version).await?.needs_release, is_marked, "{holder:?}");
    }
    Ok(())
}

#[laravel::test]
async fn the_right_to_release_counts_at_that_moment(app: Application) -> laravel::Result<()> {
    let _app = app;
    let people = people().await?;
    let mut version = version_of(&people.dataset).await?;
    update!(version { released_at: None }).await?;

    // As if the right had ended after the version was found.
    let colleague = Visitor::in_browser(Some(people.colleague.clone()));
    let refused = versions::release(&colleague, &version).await;
    assert_eq!(refused.unwrap_err().status(), 404);
    assert_eq!(fresh(&version).await?.released_at, None);

    let owner = Visitor::in_browser(Some(people.owner.clone()));
    assert!(versions::release(&owner, &version).await?.released_at.is_some());
    Ok(())
}
