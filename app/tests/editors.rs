//! What someone may do whom the owner of a dataset made an editor. `access_matrix.rs` tries every route.
mod support;

use app::models::{Dataset, DatasetKind, DatasetVersion, Grant, GrantRole, Status, Style, User, VersionStyle};
use app::policies::Visitor;
use app::services::large_files::LargeFiles;
use app::services::styles;
use app::services::tokens::Holder;
use app::services::uploads::{self, Announced};
use laravel::queue;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

use support::assistants::token;
use support::{dataset_of, editor, grant, grant_group, group_of, in_days, user, version_of};

fn share(app: &Application, owner: &User, dataset: &Dataset, form: &[(&str, &str)]) -> laravel::testing::TestRequest {
    app.post(format!("/datasets/{}/grants", dataset.id))
        .form(form.to_vec())
        .acting_as(owner)
}

/// Whether the person gets the form to change the details.
async fn edits(app: &Application, person: &User, dataset: &Dataset) -> bool {
    let status = app
        .get(format!("/datasets/{}/edit", dataset.id))
        .acting_as(person)
        .await
        .status();
    assert!(status == 200 || status == 404, "{status}");

    status == 200
}

#[laravel::test]
async fn the_owner_makes_someone_an_editor_and_a_viewer_again(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let email = person.email.as_str();

    share(&app, &owner, &dataset, &[("email", email)])
        .await
        .assert_valid(&[]);
    assert!(!edits(&app, &person, &dataset).await, "a viewer, if nothing is said");
    share(&app, &owner, &dataset, &[("email", email), ("role", "editor")])
        .await
        .assert_valid(&[]);
    assert!(edits(&app, &person, &dataset).await);
    share(&app, &owner, &dataset, &[("email", email), ("role", "viewer")])
        .await
        .assert_valid(&[]);
    assert!(!edits(&app, &person, &dataset).await);
    share(&app, &owner, &dataset, &[("email", email), ("role", "owner")])
        .await
        .assert_invalid(&["role"]);
    assert_eq!(Grant::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_group_can_edit(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let group = group_of(&[&owner, &person]).await?;
    // Their own access is to look only, and does not take away what the group may do.
    grant(&dataset, &person, None).await?;
    grant_group(&dataset, &group, None).await?;
    assert!(!edits(&app, &person, &dataset).await);

    share(&app, &owner, &dataset, &[("group", &group.name), ("role", "editor")])
        .await
        .assert_valid(&[]);
    assert!(edits(&app, &person, &dataset).await);

    Ok(())
}

/// The end of one access must not lend its role to another that has not ended.
#[laravel::test]
async fn an_ended_editor_who_may_still_look_does_not_edit(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    editor(&dataset, &person, in_days(-1)).await?;
    grant_group(&dataset, &group_of(&[&person]).await?, None).await?;

    let page = format!("/datasets/{}", dataset.id);
    app.get(page).acting_as(&person).await.assert_ok();
    assert!(!edits(&app, &person, &dataset).await);

    Ok(())
}

#[laravel::test]
async fn an_editor_sees_what_they_can_do_and_nothing_of_the_owner(app: Application) -> laravel::Result<()> {
    let (owner, person, viewer) = (user().await?, user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    editor(&dataset, &person, None).await?;
    grant(&dataset, &viewer, None).await?;
    app.post(format!("/datasets/{}/versions", dataset.id))
        .json(json!({ "name": "snow.tif", "size": 4 }))
        .acting_as(&owner)
        .await
        .assert_ok();

    let url = format!("/datasets/{}", dataset.id);
    let page = app.get(&url).acting_as(&person).await;
    page.assert_inertia()
        .equals("is_owner", false)
        .equals("can_edit", true)
        .equals("latest.name", "snow.tif")
        .equals("grants", json!([]))
        .equals("invitations", json!([]))
        .equals("agreed_access", json!(null))
        .equals("dataset.open_to_assistants", json!(null));
    assert!(!page.text().contains(&viewer.email) && !page.text().contains(&owner.email));

    let page = app.get(&url).acting_as(&viewer).await;
    page.assert_inertia()
        .equals("can_edit", false)
        .equals("latest", json!(null));

    Ok(())
}

#[laravel::test]
async fn the_list_tells_editors_about_an_upload_and_viewers_nothing(app: Application) -> laravel::Result<()> {
    let (owner, person, viewer) = (user().await?, user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    editor(&dataset, &person, None).await?;
    grant(&dataset, &viewer, None).await?;
    app.post(format!("/datasets/{}/versions", dataset.id))
        .json(json!({ "name": "snow.tif", "size": 4 }))
        .acting_as(&owner)
        .await
        .assert_ok();

    for (someone, state) in [(&person, json!("uploading")), (&viewer, json!(null))] {
        let page = app.get("/datasets").acting_as(someone).await;
        assert_eq!(page.assert_inertia().prop("datasets.0.state"), Some(&state));
    }

    Ok(())
}

#[laravel::test]
async fn an_editor_uploads_and_releases_a_correction(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    version_of(&dataset).await?;
    editor(&dataset, &person, None).await?;

    let upload = app
        .post(format!("/datasets/{}/versions", dataset.id))
        .json(json!({ "name": "snow.tif", "size": 4, "change_note": "Two stations corrected." }))
        .acting_as(&person)
        .await;
    upload.assert_ok();
    let id = upload.json()["version_id"].as_str().expect("an id").to_owned();
    app.put(format!("/versions/{id}/parts/1"))
        .header("content-length", "4")
        .body("part")
        .acting_as(&person)
        .await
        .assert_no_content();
    app.post(format!("/versions/{id}/complete"))
        .acting_as(&person)
        .await
        .assert_no_content();

    let mut version = DatasetVersion::find_or_fail(id.parse::<Uuid>().expect("an id")).await?;
    laravel::model::update!(version { status: Status::Ready }).await?;
    app.post(format!("/versions/{id}/release"))
        .acting_as(&person)
        .await
        .assert_redirect();
    let version = DatasetVersion::find_or_fail(version.id).await?;
    assert!(version.released_at.is_some());

    Ok(())
}

/// Their access ends between two parts. Whatever has arrived is the owner's to finish or to give up.
#[laravel::test]
async fn an_editor_whose_time_is_up_cannot_go_on_with_an_upload(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    for finishes in [true, false] {
        let (owner, person) = (user().await?, user().await?);
        let dataset = dataset_of(&owner).await?;
        let end = Timestamp::from(laravel::now().plus(1.hours()));
        editor(&dataset, &person, Some(end)).await?;
        let upload = app
            .post(format!("/datasets/{}/versions", dataset.id))
            .json(json!({ "name": "snow.tif", "size": 4 }))
            .acting_as(&person)
            .await;
        let id = upload.json()["version_id"].as_str().expect("an id").to_owned();
        let part = |by: &User| {
            app.put(format!("/versions/{id}/parts/1"))
                .header("content-length", "4")
                .body("part")
                .acting_as(by)
        };
        part(&person).await.assert_no_content();

        app.travel(1.hours());
        part(&person).await.assert_not_found();
        let complete = format!("/versions/{id}/complete");
        app.post(&complete).acting_as(&person).await.assert_not_found();
        let give_up = format!("/versions/{id}/upload");
        app.delete(&give_up).acting_as(&person).await.assert_not_found();

        let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(&owner).await;
        let shown = page.assert_inertia().prop("unfinished.0.id").cloned();
        assert_eq!(shown, Some(json!(id)), "the owner needs it to give the upload up");
        if finishes {
            app.post(&complete).acting_as(&owner).await.assert_no_content();
        } else {
            app.delete(&give_up).acting_as(&owner).await.assert_no_content();
        }
    }

    Ok(())
}

/// An editor would see the file before its release.
#[laravel::test]
async fn an_assistant_cannot_finish_an_upload_once_someone_else_may_edit(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (owner, person) = (user().await?, user().await?);
    let mut dataset = dataset_of(&owner).await?;
    laravel::model::update!(dataset {
        open_to_assistants: true
    })
    .await?;
    Grant::give(dataset.id, person.id, GrantRole::Viewer, None).await?;
    let assistant = token(&owner, Holder::Assistant).await?;
    let upload = app
        .post(format!("/api/datasets/{}/versions", dataset.id))
        .json(json!({ "name": "snow.tif", "size": 4 }))
        .token(assistant.plain_text())
        .await;
    let id = upload.json()["version_id"].as_str().expect("an id").to_owned();
    let part = || {
        app.put(format!("/api/versions/{id}/parts/1"))
            .header("content-length", "4")
            .body("part")
            .token(assistant.plain_text())
    };
    part().await.assert_no_content();

    Grant::give(dataset.id, person.id, GrantRole::Editor, None).await?;
    part().await.assert_not_found();
    app.post(format!("/api/versions/{id}/complete"))
        .token(assistant.plain_text())
        .await
        .assert_not_found();
    app.post(format!("/versions/{id}/complete"))
        .acting_as(&owner)
        .await
        .assert_no_content();

    Ok(())
}

/// Joining the parts, or reading a file for its colours, takes a while after the first check.
#[laravel::test]
async fn access_that_ends_during_a_request_no_longer_counts(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let styled = version_of(&dataset).await?;
    let given = editor(&dataset, &person, None).await?;
    let visitor = Visitor::in_browser(Some(person.clone()));
    let files = app.resolve::<LargeFiles>().await;
    let announced = Announced {
        name: "snow.tif",
        size: 4,
        change_note: None,
        needs_release: false,
    };
    let kind = uploads::kind_of(dataset.kind, "snow.tif").expect("a kind");
    let upload = uploads::start(&files, &visitor, &dataset, announced, kind).await?;
    app.put(format!("/versions/{}/parts/1", upload.id))
        .header("content-length", "4")
        .body("part")
        .acting_as(&person)
        .await
        .assert_no_content();
    let style: Style = serde_json::from_value(json!({ "type": "ramp", "min": 0.0, "max": 1.0, "ramp": "magma" }))?;
    styles::save(&visitor, &styled, &style, person.id).await?;

    // Someone whose account is disabled meanwhile is a guest too.
    let mut disabled = person.clone();
    laravel::model::update!(disabled {
        disabled_at: laravel::now()
    })
    .await?;
    let late = uploads::complete(&files, Some(&visitor), &upload).await;
    assert_eq!(late.expect_err("disabled by now").status(), 404);
    laravel::model::update!(disabled {
        disabled_at: None::<Timestamp>
    })
    .await?;

    given.delete().await?;
    let refused = [
        styles::save(&visitor, &styled, &style, person.id).await,
        styles::forget(&visitor, &styled).await,
        uploads::complete(&files, Some(&visitor), &upload).await,
        uploads::give_up(&files, Some(&visitor), &upload).await.map(drop),
    ];
    for refused in refused {
        assert_eq!(refused.expect_err("no longer an editor").status(), 404);
    }
    assert_eq!(VersionStyle::query().count().await?, 1);
    let left = DatasetVersion::find_or_fail(upload.id).await?;
    assert_eq!(left.status, Status::Uploading);

    // The file is whole by now, and the owner can still send it on.
    let owner = Visitor::in_browser(Some(owner));
    uploads::complete(&files, Some(&owner), &upload).await?;
    let left = DatasetVersion::find_or_fail(upload.id).await?;
    assert_eq!(left.status, Status::Converting);

    Ok(())
}

/// Until faces are covered and someone has checked them.
#[laravel::test]
async fn photos_have_no_editors(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let mut dataset = dataset_of(&owner).await?;
    laravel::model::update!(dataset {
        kind: DatasetKind::Images
    })
    .await?;
    editor(&dataset, &person, None).await?;
    assert!(!edits(&app, &person, &dataset).await);

    Ok(())
}

/// Text in the dataset could trick the assistant, and an editor's changes reach the owner and others.
#[laravel::test]
async fn an_editors_assistant_only_reads_and_the_owners_does_not_edit_beside_one(
    app: Application,
) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let mut dataset = dataset_of(&owner).await?;
    laravel::model::update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let edit = |secret: String| {
        app.patch(format!("/api/datasets/{}", dataset.id))
            .json(json!({ "title": "Changed" }))
            .token(secret.as_str())
    };

    let of_owner = token(&owner, Holder::Assistant).await?;
    edit(of_owner.plain_text().to_owned()).await.assert_ok();
    editor(&dataset, &person, None).await?;
    edit(of_owner.plain_text().to_owned()).await.assert_not_found();
    let of_editor = token(&person, Holder::Assistant).await?;
    edit(of_editor.plain_text().to_owned()).await.assert_not_found();
    let script = token(&person, Holder::Script).await?;
    edit(script.plain_text().to_owned()).await.assert_ok();

    Ok(())
}
