//! Taking a version back, and giving it out again. `access_matrix.rs` tries every route on a withdrawn version.

mod support;

use app::models::{Dataset, DatasetVersion, Kind, Status, User};
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::{People, people, raster, tile_at, version_of};

async fn withdraw(app: &Application, person: &User, version: &DatasetVersion, reason: &str) -> TestResponse {
    app.post(format!("/versions/{}/withdraw", version.id))
        .form([("reason", reason)])
        .acting_as(person)
        .await
}

async fn undo(app: &Application, person: &User, version: &DatasetVersion) -> TestResponse {
    app.delete(format!("/versions/{}/withdraw", version.id))
        .acting_as(person)
        .await
}

async fn page(app: &Application, person: &User, dataset: &Dataset) -> TestResponse {
    app.get(format!("/datasets/{}", dataset.id)).acting_as(person).await
}

#[laravel::test]
async fn the_next_request_for_a_withdrawn_version_is_refused(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let (_dir, file) = raster::elevation();
    let version = raster::raster_version(&app, dataset, &file).await?;
    let (x, y) = tile_at(raster::ZOOM, raster::LONGITUDE, raster::LATITUDE);
    let addresses = [
        format!("/versions/{}/download", version.id),
        format!("/versions/{}/raster/{}/{x}/{y}", version.id, raster::ZOOM),
    ];
    let ask = async |person: &User, address: &str, headers: &[(&'static str, String)]| {
        let mut request = app.get(address);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        request.acting_as(person).await
    };
    let mut before = Vec::new();
    for address in &addresses {
        let answer = ask(colleague, address, &[]).await;
        before.push((
            answer.header("etag").unwrap().to_owned(),
            answer.assert_ok().bytes().clone(),
        ));
    }

    withdraw(&app, owner, &version, "Wrong unit")
        .await
        .assert_redirect_to("/");
    for (address, (etag, bytes)) in addresses.iter().zip(&before) {
        for headers in [
            vec![],
            vec![("if-none-match", etag.clone())],
            vec![("if-none-match", "*".to_owned())],
            vec![("range", "bytes=0-9".to_owned()), ("if-range", etag.clone())],
        ] {
            let answer = ask(colleague, address, &headers).await;
            assert_eq!(answer.status(), 410, "{address} {headers:?}");
        }
        // The owner can still look for the fault.
        assert!(ask(owner, address, &[]).await.assert_ok().bytes() == bytes);
    }

    undo(&app, owner, &version).await.assert_redirect_to("/");
    for (address, (etag, bytes)) in addresses.iter().zip(&before) {
        let answer = ask(colleague, address, &[]).await;
        assert!(answer.assert_ok().bytes() == bytes);
        assert_eq!(answer.header("etag"), Some(etag.as_str()));
    }
    Ok(())
}

#[laravel::test]
async fn the_page_says_that_a_version_is_withdrawn_and_shows_no_older_one(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    version_of(dataset).await?;
    let newest = create!(DatasetVersion {
        dataset_id: dataset.id,
        number: 2,
        kind: Kind::Raster,
        status: Status::Ready,
        original_key: "originals/test",
        original_name: "secret-name.tif",
        size_bytes: 1,
        released_at: laravel::now(),
    })
    .await?;
    page(&app, colleague, dataset)
        .await
        .assert_inertia()
        .equals("file.withdrawn", None::<()>);

    withdraw(&app, owner, &newest, "The height is in feet")
        .await
        .assert_redirect_to("/");
    let seen = page(&app, colleague, dataset).await;
    seen.assert_inertia()
        .has("file.withdrawn.at")
        .equals("file.withdrawn.reason", "The height is in feet")
        .equals("file.ready", None::<()>)
        .equals("file.map", None::<()>);
    assert!(!seen.text().contains("secret-name.tif"));
    page(&app, owner, dataset)
        .await
        .assert_inertia()
        .equals("file.withdrawn.reason", "The height is in feet")
        .equals("file.ready.id", newest.id.to_string());

    undo(&app, owner, &newest).await;
    page(&app, colleague, dataset)
        .await
        .assert_inertia()
        .equals("file.withdrawn", None::<()>)
        .equals("file.ready.id", newest.id.to_string());
    Ok(())
}

#[laravel::test]
async fn withdrawing_again_keeps_the_date_and_the_reason(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_of(&people.dataset).await?;

    withdraw(&app, &people.owner, &version, "Wrong unit")
        .await
        .assert_redirect_to("/");
    let first = DatasetVersion::find_or_fail(version.id).await?;
    app.travel(1.days());
    withdraw(&app, &people.owner, &version, "")
        .await
        .assert_redirect_to("/");

    let second = DatasetVersion::find_or_fail(version.id).await?;
    assert!(first.withdrawn_at.is_some());
    assert_eq!(second.withdrawn_at, first.withdrawn_at);
    assert_eq!(second.withdrawn_reason.as_deref(), Some("Wrong unit"));

    // Undoing twice is fine too.
    for _ in 0..2 {
        undo(&app, &people.owner, &version).await.assert_redirect_to("/");
    }
    let version = DatasetVersion::find_or_fail(version.id).await?;
    assert_eq!((version.withdrawn_at, version.withdrawn_reason), (None, None));
    Ok(())
}

#[laravel::test]
async fn only_a_ready_version_can_be_withdrawn_and_a_reason_has_limits(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut version = version_of(&people.dataset).await?;

    for reason in ["x".repeat(1001), "a\0b".to_owned()] {
        withdraw(&app, &people.owner, &version, &reason)
            .await
            .assert_invalid(&["reason"]);
    }
    for status in [Status::Uploading, Status::Converting, Status::Failed] {
        update!(version { status: status }).await?;
        let refused = withdraw(&app, &people.owner, &version, "").await;
        assert_eq!(refused.status(), 409, "{status:?}");
    }
    assert_eq!(DatasetVersion::find_or_fail(version.id).await?.withdrawn_at, None);
    Ok(())
}
