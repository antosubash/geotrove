//! How owners put a dataset into a project, take it out, and choose who may see it.
mod support;

use app::models::{
    AgreedAccess, Attachment, Dataset, DatasetKind, DatasetVersion, Project, ProjectAccess, Role, Status,
};
use app::models::{ProjectMember, User};
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use support::levels::open;
use support::raster::{elevation, raster_version};
use support::vector::{cities, vector_version};
use support::{People, comparable, member, people, project_of, user};

/// The people, with a dataset that is ready to be opened. Its owner contributes to `project` in `people`.
async fn ready(app: &Application) -> laravel::Result<(People, DatasetVersion)> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(app, &people.dataset, &file).await?;
    member(&people.project, &people.owner, Role::Contributor, None).await?;

    Ok((people, version))
}

fn set(app: &Application, people: &People, wish: Value) -> TestRequest {
    app.patch(format!("/datasets/{}/project", people.dataset.id))
        .json(wish)
        .acting_as(&people.owner)
}

async fn assert_is(
    people: &People,
    project: Option<&Project>,
    agreed: Option<AgreedAccess>,
    case: &str,
) -> laravel::Result<()> {
    let dataset = Dataset::find_or_fail(people.dataset.id).await?;
    assert_eq!(
        (dataset.project_id, dataset.agreed_access),
        (project.map(|project| project.id), agreed),
        "{case}"
    );

    Ok(())
}

async fn page(app: &Application, people: &People) -> TestResponse {
    app.get(format!("/datasets/{}/project", people.dataset.id))
        .acting_as(&people.owner)
        .await
}

async fn set_role(
    people: &People,
    change: impl AsyncFnOnce(ProjectMember) -> laravel::Result<()>,
) -> laravel::Result<()> {
    let member = ProjectMember::query()
        .filter(ProjectMember::project_id.eq(people.project.id) & ProjectMember::user_id.eq(people.owner.id))
        .first_or_fail()
        .await?;
    change(member).await
}

#[laravel::test]
async fn a_dataset_in_a_project_is_held_back_until_its_owner_agrees(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    let url = format!("/datasets/{}", people.dataset.id);
    let project = &people.project;

    set(&app, &people, json!({ "project": project.id }))
        .await
        .assert_valid(&[]);
    assert_is(&people, Some(project), None, "joined").await?;
    app.get(&url)
        .acting_as(people.named("project member"))
        .await
        .assert_not_found();

    set(
        &app,
        &people,
        json!({ "project": project.id, "agreed_access": "shared" }),
    )
    .await
    .assert_valid(&[]);
    assert_is(&people, Some(project), Some(AgreedAccess::Shared), "agreed").await?;
    app.get(&url)
        .acting_as(people.named("project member"))
        .await
        .assert_ok();

    // A project that opens later does not take the dataset with it.
    let mut opened = Project::find_or_fail(project.id).await?;
    update!(opened {
        access: ProjectAccess::Public
    })
    .await?;
    app.get(&url).await.assert_not_found();

    Ok(())
}

/// Whoever may not put datasets there must not learn whether the project exists.
#[laravel::test]
async fn a_project_that_someone_does_not_contribute_to_answers_like_a_missing_one(
    app: Application,
) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    let not_a_member = project_of(&user().await?, ProjectAccess::Shared).await?;
    let public = project_of(&user().await?, ProjectAccess::Public).await?;
    let viewer = project_of(&user().await?, ProjectAccess::Public).await?;
    member(&viewer, &people.owner, Role::Viewer, None).await?;
    let over = project_of(&user().await?, ProjectAccess::Shared).await?;
    member(&over, &people.owner, Role::Contributor, support::in_days(-1)).await?;
    // Its owner has closed it to everyone else.
    let private = project_of(&user().await?, ProjectAccess::Private).await?;
    member(&private, &people.owner, Role::Contributor, None).await?;

    for rest in [
        json!({}),
        json!({ "agreed_access": "shared" }),
        // Whatever else is wrong with the request must not make a difference.
        json!({ "agreed_access": "public" }),
        json!({ "agreed_access": "public", "confirmed": true, "versions": [version.id] }),
    ] {
        let mut answers = Vec::new();
        for id in [
            laravel::str::uuid7(),
            not_a_member.id,
            public.id,
            viewer.id,
            over.id,
            private.id,
        ] {
            let mut wish = rest.clone();
            wish["project"] = json!(id);
            let response = set(&app, &people, wish).await;
            assert_eq!(response.status(), 404, "{rest}");
            answers.push(comparable(&response, &id.to_string()));
        }
        assert!(answers.iter().all(|answer| *answer == answers[0]), "{rest}");
    }
    assert_is(&people, None, None, "nothing changed").await?;

    // The page does not offer them either.
    let page = page(&app, &people)
        .await
        .assert_ok()
        .assert_inertia()
        .page()
        .props
        .clone();
    let offered = page["projects"].as_array().expect("projects").clone();
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0]["id"], json!(people.project.id));

    Ok(())
}

#[laravel::test]
async fn a_former_contributor_can_close_a_dataset_but_not_open_it_further(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    let project = &people.project;
    let public = json!({ "agreed_access": "public", "confirmed": true, "versions": [version.id] });

    for case in ["removed", "over", "viewer", "private"] {
        open(&people, Some(AgreedAccess::Shared), Some(ProjectAccess::Shared)).await?;
        ProjectMember::query()
            .filter(ProjectMember::user_id.eq(people.owner.id))
            .delete()
            .await?;
        member(project, &people.owner, Role::Contributor, None).await?;
        match case {
            "removed" => set_role(&people, async |member| member.delete().await.map(|_| ())).await?,
            "over" => {
                set_role(&people, async |mut member| {
                    update!(member {
                        expires_at: support::in_days(-1)
                    })
                    .await
                })
                .await?;
            }
            "viewer" => set_role(&people, async |mut member| update!(member { role: Role::Viewer }).await).await?,
            _ => open(&people, Some(AgreedAccess::Shared), Some(ProjectAccess::Private)).await?,
        }

        let shown = page(&app, &people).await;
        shown.assert_ok().assert_inertia().equals("may_open_further", false);
        // Only someone who may still open the project learns what it is called now.
        assert_eq!(shown.text().contains(&project.name), case == "viewer", "{case}");

        let mut named = public.clone();
        named["project"] = json!(project.id);
        set(&app, &people, named).await.assert_not_found();
        let unnamed = set(&app, &people, public.clone()).await;
        unnamed.assert_invalid(&["project"]);
        assert_is(&people, Some(project), Some(AgreedAccess::Shared), case).await?;

        // Less always works, with or without naming the project.
        set(
            &app,
            &people,
            json!({ "project": project.id, "agreed_access": "shared" }),
        )
        .await
        .assert_valid(&[]);
        set(&app, &people, json!({ "agreed_access": null }))
            .await
            .assert_valid(&[]);
        assert_is(&people, Some(project), None, case).await?;
        set(&app, &people, json!({ "project": null })).await.assert_valid(&[]);
        assert_is(&people, None, None, case).await?;
    }

    Ok(())
}

/// One that was agreed to be public, but that its project kept to its members, would otherwise open by leaving.
#[laravel::test]
async fn a_dataset_that_leaves_its_project_is_held_back(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    let url = format!("/datasets/{}", people.dataset.id);
    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Shared)).await?;

    for level in ["shared", "public"] {
        let wish = json!({ "project": null, "agreed_access": level, "confirmed": true, "versions": [version.id] });
        set(&app, &people, wish).await.assert_invalid(&["agreed_access"]);
        assert_is(&people, Some(&people.project), Some(AgreedAccess::Public), level).await?;
    }
    let left = set(&app, &people, json!({ "project": null })).await;
    left.assert_valid(&[]);
    let told = left.session("status").expect("a message").to_string();
    assert!(told.contains("held back"), "{told}");
    assert_is(&people, None, None, "left").await?;
    app.get(&url).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn moving_to_another_project_opens_no_more_than_was_asked_for(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    let own = project_of(&people.owner, ProjectAccess::Private).await?;
    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Shared)).await?;

    // What was agreed for one project does not count for the next.
    set(&app, &people, json!({ "project": own.id })).await.assert_valid(&[]);
    assert_is(&people, Some(&own), None, "moved").await?;

    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Shared)).await?;
    let mut wish = json!({ "project": own.id, "agreed_access": "public" });
    set(&app, &people, wish.clone()).await.assert_invalid(&["confirmed"]);
    wish["confirmed"] = json!(true);
    wish["versions"] = json!([version.id]);
    set(&app, &people, wish).await.assert_valid(&[]);
    assert_is(&people, Some(&own), Some(AgreedAccess::Public), "confirmed").await?;

    Ok(())
}

#[laravel::test]
async fn an_owner_makes_a_dataset_public_after_seeing_what_opens(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = cities();
    let mut version = vector_version(&app, &people.dataset, &file).await?;
    let mut facts = version.meta.clone().expect("facts");
    facts["layers"][0]["source"]["columns"] =
        json!([{ "name": "name", "type": "String" }, { "name": "contact", "type": "Binary" }]);
    update!(version { meta: facts }).await?;
    let attachment = create!(Attachment {
        version_id: version.id,
        name: "legend.txt",
        size_bytes: 3,
        checksum: "",
        key: "none",
    })
    .await?;
    let url = format!("/datasets/{}", people.dataset.id);

    let shown = page(&app, &people)
        .await
        .assert_ok()
        .assert_inertia()
        .page()
        .props
        .clone();
    let opening = &shown["opening"];
    assert_eq!(opening["blocked"], json!(null));
    assert_eq!(opening["versions"][0]["id"], json!(version.id));
    assert_eq!(opening["versions"][0]["attachments"][0]["name"], json!(attachment.name));
    // Also a column that the map leaves out.
    assert_eq!(
        opening["versions"][0]["layers"],
        json!([{ "name": "places", "columns": ["name", "contact"] }])
    );

    let wish = |confirmed: bool, versions: Vec<Uuid>| json!({ "project": null, "agreed_access": "public", "confirmed": confirmed, "versions": versions });
    set(&app, &people, wish(false, vec![version.id]))
        .await
        .assert_invalid(&["confirmed"]);
    // The list that was confirmed is not what would open.
    for other in [
        vec![],
        vec![laravel::str::uuid7()],
        vec![version.id, laravel::str::uuid7()],
    ] {
        set(&app, &people, wish(true, other))
            .await
            .assert_invalid(&["confirmed"]);
    }
    assert_is(&people, None, None, "not confirmed").await?;
    app.get(&url).await.assert_not_found();

    set(&app, &people, wish(true, vec![version.id])).await.assert_valid(&[]);
    app.get(&url).await.assert_ok();

    // Saving again what is so already asks for nothing.
    set(&app, &people, json!({ "project": null, "agreed_access": "public" }))
        .await
        .assert_valid(&[]);
    app.get(&url).await.assert_ok();

    set(&app, &people, json!({ "project": null, "agreed_access": null }))
        .await
        .assert_valid(&[]);
    app.get(&url).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn nothing_goes_public_that_cannot_be_shown_first(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    let wish = json!({ "project": null, "agreed_access": "public", "confirmed": true, "versions": [version.id] });

    let refused = async |case: &str| -> laravel::Result<()> {
        let shown = page(&app, &people)
            .await
            .assert_ok()
            .assert_inertia()
            .page()
            .props
            .clone();
        assert!(shown["opening"]["blocked"].is_string(), "{case}");
        set(&app, &people, wish.clone())
            .await
            .assert_invalid(&["agreed_access"]);
        assert_is(&people, None, None, case).await
    };

    let mut changed = version.clone();
    update!(changed {
        withdrawn_at: laravel::now()
    })
    .await?;
    refused("withdrawn").await?;
    update!(changed { withdrawn_at: None }).await?;

    // The first file opens once it is ready, without anyone having seen what is in it.
    update!(changed { released_at: None }).await?;
    for status in [Status::Uploading, Status::Importing, Status::Converting] {
        let next = create!(DatasetVersion {
            dataset_id: people.dataset.id,
            number: 2,
            kind: version.kind,
            status: status,
            original_key: "none",
            original_name: "next.tif",
            size_bytes: 1,
        })
        .await?;
        refused("on its way").await?;
        next.delete().await?;
    }

    update!(changed { status: Status::Failed }).await?;
    refused("failed").await?;

    Ok(())
}

/// Its release is a step of its own.
#[laravel::test]
async fn a_corrected_file_that_waits_is_neither_opened_nor_in_the_way(app: Application) -> laravel::Result<()> {
    let (people, first) = ready(&app).await?;
    let mut second = create!(DatasetVersion {
        dataset_id: people.dataset.id,
        number: 2,
        kind: first.kind,
        status: Status::Converting,
        original_key: "none",
        original_name: "next.tif",
        size_bytes: 1,
        meta: first.meta.clone(),
    })
    .await?;
    for status in [Status::Converting, Status::Ready] {
        update!(second { status: status }).await?;
        page(&app, &people)
            .await
            .assert_inertia()
            .equals("opening.blocked", Value::Null)
            .equals("opening.versions.0.id", first.id.to_string())
            .missing("opening.versions.1");
    }

    let wish = json!({ "project": null, "agreed_access": "public", "confirmed": true, "versions": [first.id] });
    set(&app, &people, wish).await.assert_valid(&[]);
    app.get(format!("/versions/{}/download", first.id)).await.assert_ok();
    app.get(format!("/versions/{}/download", second.id))
        .await
        .assert_not_found();

    Ok(())
}

/// Making an older file available again asks for no confirmation, so it is confirmed now.
#[laravel::test]
async fn an_older_withdrawn_version_is_on_the_list(app: Application) -> laravel::Result<()> {
    let (people, mut first) = ready(&app).await?;
    update!(first {
        withdrawn_at: laravel::now()
    })
    .await?;
    let second = create!(DatasetVersion {
        dataset_id: people.dataset.id,
        number: 2,
        kind: first.kind,
        status: Status::Ready,
        original_key: "none",
        original_name: "next.tif",
        size_bytes: 1,
        released_at: laravel::now(),
        meta: first.meta.clone(),
    })
    .await?;

    page(&app, &people)
        .await
        .assert_inertia()
        .equals("opening.blocked", Value::Null)
        .equals("opening.versions.0.withdrawn", false)
        .equals("opening.versions.1.id", first.id.to_string())
        .equals("opening.versions.1.withdrawn", true);
    let wish = |versions: Vec<Uuid>| json!({ "project": null, "agreed_access": "public", "confirmed": true, "versions": versions });
    set(&app, &people, wish(vec![second.id]))
        .await
        .assert_invalid(&["confirmed"]);
    set(&app, &people, wish(vec![first.id, second.id]))
        .await
        .assert_valid(&[]);
    // It stays closed until then.
    let download = app.get(format!("/versions/{}/download", first.id)).await;
    assert_eq!(download.status(), 410);

    Ok(())
}

#[laravel::test]
async fn members_need_a_project_and_photos_stay_closed(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    set(&app, &people, json!({ "project": null, "agreed_access": "shared" }))
        .await
        .assert_invalid(&["agreed_access"]);
    set(&app, &people, json!({ "agreed_access": "everyone" }))
        .await
        .assert_invalid(&["agreed_access"]);

    let mut dataset = people.dataset.clone();
    update!(dataset {
        kind: DatasetKind::Images
    })
    .await?;
    for wish in [
        json!({ "project": people.project.id }),
        json!({ "project": people.project.id, "agreed_access": "shared" }),
        json!({ "project": null, "agreed_access": "public", "confirmed": true, "versions": [version.id] }),
    ] {
        let response = set(&app, &people, wish).await;
        assert_eq!(response.status(), 422);
    }
    assert_is(&people, None, None, "photos").await?;

    Ok(())
}

#[laravel::test]
async fn the_dataset_page_says_who_sees_it_and_names_the_project_only_to_those_who_may_see_it(
    app: Application,
) -> laravel::Result<()> {
    let people = people().await?;
    let url = format!("/datasets/{}", people.dataset.id);
    let seen_by = async |person: &User| {
        app.get(&url)
            .acting_as(person)
            .await
            .assert_ok()
            .assert_inertia()
            .page()
            .props
            .clone()
    };

    for (agreed, access, reach) in [
        (None, None, "nobody"),
        (None, Some(ProjectAccess::Public), "nobody"),
        (Some(AgreedAccess::Shared), Some(ProjectAccess::Private), "nobody"),
        (Some(AgreedAccess::Public), Some(ProjectAccess::Shared), "members"),
        (Some(AgreedAccess::Shared), Some(ProjectAccess::Public), "members"),
        (Some(AgreedAccess::Internal), Some(ProjectAccess::Shared), "members"),
        (
            Some(AgreedAccess::Internal),
            Some(ProjectAccess::Public),
            "staff_and_members",
        ),
        (
            Some(AgreedAccess::Public),
            Some(ProjectAccess::Internal),
            "staff_and_members",
        ),
        (Some(AgreedAccess::Internal), None, "staff"),
        (Some(AgreedAccess::Public), Some(ProjectAccess::Public), "everyone"),
        (Some(AgreedAccess::Public), None, "everyone"),
    ] {
        open(&people, agreed, access).await?;
        let case = format!("{agreed:?} {access:?}");
        let owner = seen_by(&people.owner).await;
        assert_eq!(owner["seen_by"], json!(reach), "{case}");
        // The colleague sees the dataset, but is not in the project.
        let colleague = seen_by(&people.colleague).await;
        assert_eq!(colleague["seen_by"], json!(null), "{case}");
        assert_eq!(colleague["agreed_access"], json!(null), "{case}");
        let named = access == Some(ProjectAccess::Public);
        for page in [&owner, &colleague] {
            assert_eq!(page["project"]["name"] == json!(people.project.name), named, "{case}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn an_owner_opens_a_dataset_to_staff_after_seeing_what_opens(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    let wish = |agreed: &str, confirmed: bool| json!({ "project": null, "agreed_access": agreed, "confirmed": confirmed, "versions": [version.id] });
    let url = format!("/datasets/{}", people.dataset.id);
    let status = async |who: &str| app.get(&url).acting_as(people.named(who)).await.status().as_u16();

    set(&app, &people, wish("internal", false))
        .await
        .assert_invalid(&["confirmed"]);
    assert_eq!(status("staff").await, 404);

    set(&app, &people, wish("internal", true)).await.assert_valid(&[]);
    assert_eq!(status("staff").await, 200);
    assert_eq!(status("former staff").await, 404);
    app.get(&url).await.assert_not_found();

    // Everyone is more than staff, so that is asked again.
    set(&app, &people, wish("public", false))
        .await
        .assert_invalid(&["confirmed"]);
    set(&app, &people, wish("public", true)).await.assert_valid(&[]);
    app.get(&url).await.assert_ok();

    // Closing it further asks nothing, and counts at once.
    set(&app, &people, wish("internal", false)).await.assert_valid(&[]);
    app.get(&url).await.assert_not_found();
    assert_eq!(status("staff").await, 200);
    set(&app, &people, wish("", false)).await.assert_valid(&[]);
    assert_eq!(status("staff").await, 404);

    Ok(())
}
