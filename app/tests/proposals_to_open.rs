//! Versions that an assistant wants to release and datasets that it wants to make public.
mod support;

use app::models::{AgreedAccess, Dataset, DatasetVersion, Grant, GrantRole, ProjectAccess, Status};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;
use support::proposals::Scene;
use support::vector::{cities, vector_version};
use support::{in_days, member, project_of, version_of};

/// A corrected file after one that everyone with access sees already.
async fn waiting(scene: &Scene) -> laravel::Result<DatasetVersion> {
    version_of(&scene.dataset).await?;
    let (_dir, file) = cities();
    let mut version = vector_version(&scene.app, &scene.dataset, &file).await?;
    update!(version {
        released_at: None::<Timestamp>,
        change_note: "Two cities more".to_owned(),
    })
    .await?;

    Ok(version)
}

async fn is_released(version: &DatasetVersion) -> laravel::Result<bool> {
    Ok(DatasetVersion::find_or_fail(version.id).await?.released_at.is_some())
}

/// Whether someone without an account can open the dataset.
async fn is_public(scene: &Scene) -> bool {
    let page = scene.app.get(format!("/api/datasets/{}", scene.dataset.id));
    page.await.status() == 200
}

async fn answered(scene: &Scene, url: &str, seen: &Value) -> laravel::testing::TestResponse {
    scene.answer(url, json!({ "seen": seen, "confirmed": true })).await
}

#[laravel::test]
async fn a_version_is_released_at_once_only_if_nobody_else_sees_the_dataset(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let version = waiting(&scene).await?;
    let asked = json!({ "version_id": version.id });

    Grant::give(scene.dataset.id, scene.grace.id, GrantRole::Viewer, None).await?;
    let url = scene.propose("release_version", asked.clone()).await;
    assert!(!is_released(&version).await?);

    Grant::query().delete().await?;
    let done = scene.call("release_version", asked.clone()).await;
    assert_eq!(done["structuredContent"]["number"], 2, "{done}");
    assert!(is_released(&version).await?);
    // Again changes nothing, also once others see it.
    Grant::give(scene.dataset.id, scene.grace.id, GrantRole::Viewer, None).await?;
    let again = scene.call("release_version", asked).await;
    assert_eq!(again["structuredContent"]["number"], 2, "{again}");

    // What it proposed before has nothing left to do.
    let page = scene.page(&url).await;
    assert_eq!(page["proposal"]["blocked"], "This version is released already.");

    Ok(())
}

#[laravel::test]
async fn the_owner_reads_what_a_version_holds_before_others_get_it(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let mut version = waiting(&scene).await?;
    Grant::give(scene.dataset.id, scene.grace.id, GrantRole::Viewer, None).await?;
    let url = scene
        .propose("release_version", json!({ "version_id": version.id }))
        .await;

    let page = scene.page(&url).await;
    let change = &page["proposal"]["change"];
    assert_eq!(change["kind"], "release");
    assert_eq!(change["is_older"], false);
    assert_eq!(change["now"]["seen_by"], "nobody");
    assert_eq!(change["version"]["number"], 2);
    assert_eq!(change["version"]["change_note"], "Two cities more");
    assert_eq!(change["version"]["layers"][0]["name"], "places", "{change}");
    assert_eq!(page["proposal"]["blocked"], json!(null));

    // Nobody lets others see what they could not look at first.
    let meta = version.meta.clone();
    update!(version { meta: None::<Value> }).await?;
    let unread = scene.page(&url).await;
    assert_ne!(unread["proposal"]["blocked"], json!(null));
    scene.confirm(&url, &unread["seen"]).await.assert_invalid(&["seen"]);
    update!(version { meta: meta }).await?;

    scene
        .confirm(&url, &page["seen"])
        .await
        .assert_redirect_to("/proposals");
    assert!(is_released(&version).await?);
    assert_eq!(scene.state(&url).await, "confirmed");

    Ok(())
}

#[laravel::test]
async fn a_version_that_is_not_ready_or_withdrawn_is_not_released(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let mut version = waiting(&scene).await?;
    Grant::give(scene.dataset.id, scene.grace.id, GrantRole::Viewer, None).await?;
    let asked = json!({ "version_id": version.id });
    let url = scene.propose("release_version", asked.clone()).await;

    update!(version {
        withdrawn_at: laravel::now()
    })
    .await?;
    let refused = scene.call("release_version", asked.clone()).await;
    assert!(refused.to_string().contains("withdrawn version"), "{refused}");
    let page = scene.page(&url).await;
    assert_eq!(page["proposal"]["blocked"], "A withdrawn version cannot be released.");
    scene.confirm(&url, &page["seen"]).await.assert_invalid(&["seen"]);

    update!(version {
        withdrawn_at: None::<Timestamp>,
        status: Status::Converting
    })
    .await?;
    let refused = scene.call("release_version", asked).await;
    assert!(refused.to_string().contains("that is ready"), "{refused}");
    assert!(!is_released(&version).await?);

    Ok(())
}

#[laravel::test]
async fn a_dataset_is_public_only_after_the_owner_checked_the_list(app: Application) -> laravel::Result<()> {
    let mut scene = Scene::new(app).await?;
    let (_dir, file) = cities();
    vector_version(&scene.app, &scene.dataset, &file).await?;
    update!(scene.dataset {
        public_from: in_days(5)
    })
    .await?;
    let on = Dataset::find_or_fail(scene.dataset.id).await?.public_from;
    let url = scene.propose("publish_dataset", json!({})).await;
    assert!(!is_public(&scene).await);

    let page = scene.page(&url).await;
    let shown = &page["proposal"];
    assert_eq!(shown["change"]["kind"], "publish");
    assert_eq!(shown["change"]["now"]["seen_by"], "nobody");
    assert_eq!(shown["change"]["now"]["public_from"], json!(on));
    assert_eq!(shown["change"]["project"], json!(null));
    assert_eq!(shown["opens"]["details"]["title"], scene.dataset.title);
    assert_eq!(shown["opens"]["opening"]["versions"][0]["layers"][0]["name"], "places");

    // The tick is needed, as on the page of the dataset.
    scene.confirm(&url, &page["seen"]).await.assert_invalid(&["confirmed"]);
    assert!(!is_public(&scene).await);
    assert_eq!(scene.state(&url).await, "waiting");

    answered(&scene, &url, &page["seen"])
        .await
        .assert_redirect_to("/proposals");
    assert!(is_public(&scene).await);
    let dataset = Dataset::find_or_fail(scene.dataset.id).await?;
    assert_eq!(dataset.agreed_now(), (Some(AgreedAccess::Public), None));

    // Asking again says so, and proposes nothing.
    let again = scene.call("publish_dataset", json!({})).await;
    assert_eq!(again["structuredContent"]["public"], true, "{again}");

    Ok(())
}

#[laravel::test]
async fn a_dataset_without_a_file_to_show_is_not_made_public(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let none = scene.call("publish_dataset", json!({})).await;
    assert!(none.to_string().contains("no file that could be made public"), "{none}");

    let mut version = version_of(&scene.dataset).await?;
    update!(version {
        released_at: None::<Timestamp>
    })
    .await?;
    // An assistant is not told that there is a file that waits.
    assert_eq!(scene.call("publish_dataset", json!({})).await, none);

    Ok(())
}

#[laravel::test]
async fn another_file_after_the_look_stops_making_it_public(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let (_dir, file) = cities();
    vector_version(&scene.app, &scene.dataset, &file).await?;
    let url = scene.propose("publish_dataset", json!({})).await;
    let page = scene.page(&url).await;

    vector_version(&scene.app, &scene.dataset, &file).await?;
    answered(&scene, &url, &page["seen"]).await.assert_invalid(&["seen"]);
    assert!(!is_public(&scene).await);

    Ok(())
}

/// The assistant is not told about the project, so only the page can say what it does.
#[laravel::test]
async fn a_project_limits_who_sees_it(app: Application) -> laravel::Result<()> {
    let mut scene = Scene::new(app).await?;
    let (_dir, file) = cities();
    vector_version(&scene.app, &scene.dataset, &file).await?;
    let mut project = project_of(&scene.ada, ProjectAccess::Shared).await?;
    update!(scene.dataset {
        project_id: Some(project.id),
        agreed_access: Some(AgreedAccess::Shared),
    })
    .await?;
    let url = scene.propose("publish_dataset", json!({})).await;

    // It belongs to someone else now, who has not let Ada put datasets there.
    update!(project {
        owner_id: scene.grace.id
    })
    .await?;
    let page = scene.page(&url).await;
    let blocked = page["proposal"]["blocked"].as_str().expect("a reason");
    assert!(blocked.contains("Take it out of the project"), "{blocked}");
    answered(&scene, &url, &page["seen"]).await.assert_invalid(&["seen"]);

    member(&project, &scene.ada, app::models::Role::Contributor, None).await?;
    let page = scene.page(&url).await;
    assert_eq!(page["proposal"]["change"]["now"]["seen_by"], "members");
    assert_eq!(page["proposal"]["change"]["project"], "shared");
    answered(&scene, &url, &page["seen"])
        .await
        .assert_redirect_to("/proposals");
    assert!(!is_public(&scene).await);
    let dataset = Dataset::find_or_fail(scene.dataset.id).await?;
    assert_eq!(dataset.agreed_access, Some(AgreedAccess::Public));
    assert_eq!(dataset.project_id, Some(project.id));

    // Asking again waits for the owner, who reads why nothing is left to do.
    let url = scene.propose("publish_dataset", json!({})).await;
    let page = scene.page(&url).await;
    let blocked = page["proposal"]["blocked"].as_str().expect("a reason");
    assert!(blocked.contains("already"), "{blocked}");

    update!(project {
        access: ProjectAccess::Public
    })
    .await?;
    assert!(is_public(&scene).await);

    Ok(())
}
