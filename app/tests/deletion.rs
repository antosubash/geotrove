//! Deleting a dataset for good: its rows, its files, and whatever is at work on it.

mod support;

use std::path::Path;

use app::jobs::ImportZenodo;
use app::models::{
    AccessLog, Dataset, DatasetDeletion, DatasetKind, DatasetVersion, Grant, GrantRole, Invitation, Status, User,
};
use app::policies::Visitor;
use app::services::large_files::LargeFiles;
use app::services::{deletions, invitations, uploads};
use laravel::axum::body::Body;
use laravel::model::update;
use laravel::stream::TryStreamExt;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{queue, storage};
use support::{comparable, dataset_of, people, store_derived, user, version_of};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

const ELEVATION: &str = "../tests/data/elevation-float32.tif";

async fn delete(app: &Application, person: &User, dataset: &Dataset, title: &str) -> TestResponse {
    app.delete(format!("/datasets/{}", dataset.id))
        .form([("title", title)])
        .acting_as(person)
        .await
}

/// A version with an original and a map, both where the app keeps them.
async fn stored_version(app: &Application, dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    let key = format!("originals/{}/source.tif", version.id);
    let file = Path::new(ELEVATION);
    app.resolve::<LargeFiles>().await.store_file(&key, file).await?;
    let size = i64::try_from(std::fs::metadata(file)?.len())?;
    update!(version {
        original_key: key,
        size_bytes: size
    })
    .await?;
    store_derived(app, &version, file).await?;

    Ok(version)
}

/// Everything that the storage holds of a version, without unfinished uploads.
async fn stored(version: &DatasetVersion) -> laravel::Result<Vec<String>> {
    let mut found = Vec::new();
    for folder in ["originals", "derived", "attachments"] {
        let files = storage::disk("s3")?.all_files(&format!("{folder}/{}", version.id));
        found.extend(files.try_collect::<Vec<String>>().await?);
    }

    Ok(found)
}

/// How many deleted versions may still have files.
async fn unfinished() -> laravel::Result<u64> {
    DatasetDeletion::query()
        .filter(DatasetDeletion::version_id.is_not_null() & DatasetDeletion::files_deleted_at.is_null())
        .count()
        .await
}

#[laravel::test]
async fn deleting_leaves_no_file_and_no_answer(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (owner, dataset) = (&people.owner, &people.dataset);
    let version = stored_version(&app, dataset).await?;
    let table = format!("derived/{}/table-0.parquet", version.id);
    let attachment = format!("attachments/{}/{}/file", version.id, version.id);
    for key in [&table, &attachment] {
        storage::disk("s3")?.put(key, "x").await?;
    }
    assert_eq!(stored(&version).await?.len(), 4);
    let neighbour = stored_version(&app, &dataset_of(owner).await?).await?;
    invitations::invite(
        "partner@example.org",
        Some(invitations::Offer {
            dataset,
            owner,
            role: GrantRole::Viewer,
            access_until: None,
        }),
    )
    .await?;
    let download = format!("/versions/{}/download", version.id);
    app.get(&download).acting_as(&people.colleague).await.assert_ok();

    delete(&app, owner, dataset, &dataset.title)
        .await
        .assert_redirect_to("/datasets");

    assert_eq!(stored(&version).await?, Vec::<String>::new());
    assert_eq!(stored(&neighbour).await?.len(), 2);
    let missing = laravel::str::uuid7().to_string();
    for (address, id) in [
        (format!("/datasets/{}", dataset.id), dataset.id),
        (download, version.id),
    ] {
        let id = id.to_string();
        let answers = [&id, &missing].map(async |other| {
            let answer = app.get(address.replace(&id, other)).acting_as(owner).await;
            assert_eq!(answer.status(), 404);
            comparable(&answer, other)
        });
        let [gone, never] = answers;
        assert_eq!(gone.await, never.await);
    }
    // Who downloaded it stays known. An invitation still makes an account, but gives nothing.
    assert_eq!(AccessLog::query().count().await?, 1);
    assert_eq!(
        Grant::query().filter(Grant::dataset_id.eq(dataset.id)).count().await?,
        0
    );
    assert_eq!(Invitation::query().first_or_fail().await?.dataset_id, None);

    let listed = DatasetDeletion::query()
        .order_by(DatasetDeletion::id.asc())
        .get()
        .await?;
    let listed: Vec<_> = listed.iter().map(|row| (row.dataset_id, row.version_id)).collect();
    assert_eq!(listed, [(dataset.id, None), (dataset.id, Some(version.id))]);

    deletions::remove_files(&*app.resolve::<LargeFiles>().await, neighbour.id).await
}

#[laravel::test]
async fn the_owner_has_to_type_the_title(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset { title: "Snow  depth" }).await?;

    for wrong in ["", "snow depth", "Snow", "Snow depth 2"] {
        delete(&app, &owner, &dataset, wrong).await.assert_invalid(&["title"]);
    }
    assert_eq!(Dataset::query().count().await?, 1);

    // The page shows the two spaces as one.
    delete(&app, &owner, &dataset, " Snow depth ")
        .await
        .assert_redirect_to("/datasets");
    assert_eq!(Dataset::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn an_unfinished_upload_ends_in_the_storage(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    app.post(format!("/datasets/{}/versions", dataset.id))
        .json(json!({ "name": "snow.tif", "size": 4 }))
        .acting_as(&owner)
        .await
        .assert_ok();
    let version = DatasetVersion::query().first_or_fail().await?;
    let part = async |number: &str| {
        app.put(format!("/versions/{}/parts/{number}", version.id))
            .header("content-length", "4")
            .body("part")
            .acting_as(&owner)
            .await
    };
    part("1").await.assert_no_content();

    delete(&app, &owner, &dataset, &dataset.title)
        .await
        .assert_redirect_to("/datasets");

    let files = app.resolve::<LargeFiles>().await;
    let upload_id = version.upload_id.clone().unwrap();
    assert_eq!(files.parts(&version.original_key, &upload_id).await?, None);
    part("1").await.assert_not_found();
    // What the other requests for it do that had passed the check of access before.
    let visitor = Visitor::in_browser(Some(owner.clone()));
    assert_eq!(
        uploads::complete(&files, Some(&visitor), &version)
            .await
            .unwrap_err()
            .status(),
        409
    );
    assert!(!uploads::give_up(&files, Some(&visitor), &version).await?);
    assert_eq!(stored(&version).await?, Vec::<String>::new());
    Ok(())
}

#[laravel::test]
async fn a_version_in_every_status_can_be_deleted(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for status in [
        Status::Importing,
        Status::Uploading,
        Status::Converting,
        Status::Ready,
        Status::Failed,
    ] {
        let dataset = dataset_of(&owner).await?;
        let mut version = stored_version(&app, &dataset).await?;
        update!(version { status: status }).await?;

        delete(&app, &owner, &dataset, &dataset.title)
            .await
            .assert_redirect_to("/datasets");
        assert_eq!(stored(&version).await?, Vec::<String>::new(), "{status:?}");
        assert!(DatasetVersion::find(version.id).await?.is_none(), "{status:?}");
    }
    Ok(())
}

#[laravel::test]
async fn an_import_removes_what_it_stored_after_the_deletion(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = stored_version(&app, &dataset).await?;
    delete(&app, &owner, &dataset, &dataset.title)
        .await
        .assert_redirect_to("/datasets");
    let files = app.resolve::<LargeFiles>().await;
    files.store_file(&version.original_key, Path::new(ELEVATION)).await?;

    app.job(ImportZenodo { version_id: version.id })
        .await
        .assert_succeeded();
    assert_eq!(stored(&version).await?, Vec::<String>::new());

    Ok(())
}

/// Passes connections on to the storage while the switch is on, and cuts them all when it goes off.
async fn storage_with_a_switch(on: watch::Receiver<bool>) -> laravel::Result<String> {
    let storage = std::env::var("AWS_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:8333".to_owned());
    let storage = storage.trim_start_matches("http://").to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = format!("http://{}", listener.local_addr()?);
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let (storage, mut on) = (storage.clone(), on.clone());
            tokio::spawn(async move {
                if *on.borrow() {
                    let mut server = TcpStream::connect(storage).await?;
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut client, &mut server) => {}
                        _ = on.wait_for(|on| !on) => {}
                    }
                }
                std::io::Result::Ok(())
            });
        }
    });

    Ok(address)
}

#[laravel::test]
async fn files_go_later_if_the_storage_fails_while_deleting() -> laravel::Result<()> {
    let (switch, on) = watch::channel(true);
    let app = app::testing::configure()
        .with_env("AWS_ENDPOINT", storage_with_a_switch(on).await?)
        .create();
    app.scope(async || {
        let owner = user().await?;
        let dataset = dataset_of(&owner).await?;
        let version = stored_version(&app, &dataset).await?;

        switch.send_replace(false);
        delete(&app, &owner, &dataset, &dataset.title)
            .await
            .assert_redirect_to("/datasets");
        app.get(format!("/versions/{}/download", version.id))
            .acting_as(&owner)
            .await
            .assert_not_found();
        app.travel(3.hours());
        app.command("deletions:clean").await.assert_successful();
        assert_eq!(unfinished().await?, 1);

        switch.send_replace(true);
        assert_eq!(stored(&version).await?.len(), 2);
        app.command("deletions:clean").await.assert_successful();
        assert_eq!(stored(&version).await?, Vec::<String>::new());
        assert_eq!(unfinished().await?, 0);
        Ok(())
    })
    .await
}

#[laravel::test]
async fn what_a_late_request_stores_is_removed_too(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = stored_version(&app, &dataset).await?;
    delete(&app, &owner, &dataset, &dataset.title)
        .await
        .assert_redirect_to("/datasets");

    app.command("deletions:clean").await.assert_successful();
    assert_eq!(unfinished().await?, 1);
    let files = app.resolve::<LargeFiles>().await;
    let upload_id = files.start(&version.original_key).await?;
    files
        .store_part(&version.original_key, &upload_id, 1, 4, Body::from("late"))
        .await?;
    store_derived(&app, &version, Path::new(ELEVATION)).await?;

    app.travel(3.hours());
    app.command("deletions:clean").await.assert_successful();
    assert_eq!(files.parts(&version.original_key, &upload_id).await?, None);
    assert_eq!(stored(&version).await?, Vec::<String>::new());
    assert_eq!(unfinished().await?, 0);
    Ok(())
}

/// These had passed the check of access when the dataset was deleted.
#[laravel::test]
async fn nothing_can_be_added_to_a_deleted_dataset(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    deletions::delete(&dataset).await?;
    // Two clicks at once.
    deletions::delete(&dataset).await?;
    assert_eq!(DatasetDeletion::query().count().await?, 1);

    let files = app.resolve::<LargeFiles>().await;
    let kind = uploads::kind_of(DatasetKind::Data, "snow.tif").unwrap();
    let file = uploads::Announced {
        name: "snow.tif",
        size: 4,
        change_note: None,
        needs_release: false,
    };
    let upload = uploads::start(&files, &Visitor::in_browser(Some(owner.clone())), &dataset, file, kind).await;
    assert_eq!(upload.unwrap_err().status(), 404);
    let grant = deletions::gone_is_404(Grant::give(dataset.id, user().await?.id, GrantRole::Viewer, None).await);
    assert_eq!(grant.unwrap_err().status(), 404);
    let offer = invitations::Offer {
        dataset: &dataset,
        owner: &owner,
        role: GrantRole::Viewer,
        access_until: None,
    };
    let invited = invitations::invite("partner@example.org", Some(offer)).await;
    assert_eq!(invited.unwrap_err().status(), 404);
    Ok(())
}
