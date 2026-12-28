//! The screens where administrators manage groups, and what the owners of datasets learn of it.

mod support;

use app::models::{
    AccessLog, Action, AgreedAccess, Dataset, DatasetKind, Grant, Group, GroupMember, ProjectAccess, Role, User,
};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::levels::open;
use support::{
    administrator, dataset_of, grant, grant_group, group_of, in_days, member_group, people, project_of, user,
    version_with,
};

async fn add(app: &Application, admin: &User, group: &Group, email: &str) -> TestResponse {
    app.post(format!("/admin/groups/{}/members", group.id))
        .form([("email", email)])
        .acting_as(admin)
        .await
}

async fn remove(app: &Application, admin: &User, group: &Group, person: &User) -> TestResponse {
    app.delete(format!("/admin/groups/{}/members/{}", group.id, person.id))
        .acting_as(admin)
        .await
}

/// The changes of groups in the log of a dataset, newest first, as its owner sees them.
async fn changes(app: &Application, owner: &User, dataset: &Dataset) -> Vec<Value> {
    let page = app
        .get(format!("/datasets/{}/log", dataset.id))
        .acting_as(owner)
        .await
        .assert_inertia()
        .page()
        .clone();

    page.props["entries"]["data"]
        .as_array()
        .expect("a list")
        .iter()
        .filter(|line| line["action"] == "group_change")
        .cloned()
        .collect()
}

#[laravel::test]
async fn an_administrator_makes_names_and_deletes_a_group(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let made = app
        .post("/admin/groups")
        .form([("name", "  Soil team ")])
        .acting_as(&admin)
        .await;
    let group = Group::query().first_or_fail().await?;
    made.assert_redirect_to(format!("/admin/groups/{}", group.id));
    assert_eq!(group.name, "Soil team");

    let url = format!("/admin/groups/{}", group.id);
    app.patch(&url)
        .form([("name", "Soil and water")])
        .acting_as(&admin)
        .await
        .assert_valid(&[]);
    let list = app.get("/admin/groups").acting_as(&admin).await;
    list.assert_inertia().equals("groups.data.0.name", "Soil and water");
    list.assert_inertia().equals("groups.data.0.members", 0);

    app.delete(&url)
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/groups");
    assert_eq!(Group::query().count().await?, 0);
    app.get(&url).acting_as(&admin).await.assert_not_found();

    Ok(())
}

/// People choose a group by its name, so two that look the same would lead to the wrong one.
#[laravel::test]
async fn a_name_is_needed_and_belongs_to_one_group(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let mut soil = group_of(&[]).await?;
    update!(soil { name: "Soil team" }).await?;
    let other = group_of(&[]).await?;

    let long = "x".repeat(256);
    for name in ["", " ", "Soil team", "soil TEAM", "Soil  team", "a\0b", &long] {
        app.post("/admin/groups")
            .form([("name", name)])
            .acting_as(&admin)
            .await
            .assert_invalid(&["name"]);
        app.patch(format!("/admin/groups/{}", other.id))
            .form([("name", name)])
            .acting_as(&admin)
            .await
            .assert_invalid(&["name"]);
    }
    // Its own name does not stand in the way.
    app.patch(format!("/admin/groups/{}", soil.id))
        .form([("name", "Soil Team")])
        .acting_as(&admin)
        .await
        .assert_valid(&[]);
    assert_eq!(Group::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn people_join_and_leave(app: Application) -> laravel::Result<()> {
    let (admin, owner, person) = (administrator().await?, user().await?, user().await?);
    let group = group_of(&[]).await?;
    let dataset = dataset_of(&owner).await?;
    grant_group(&dataset, &group, None).await?;
    let sees = async || {
        let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(&person).await;
        page.status() == 200
    };
    assert!(!sees().await);

    add(&app, &admin, &group, &person.email.to_uppercase())
        .await
        .assert_valid(&[]);
    assert!(sees().await);
    let page = app.get(format!("/admin/groups/{}", group.id)).acting_as(&admin).await;
    page.assert_inertia()
        .equals("members.data.0.email", person.email.as_str());

    // Doing it again changes nothing, and says so.
    add(&app, &admin, &group, &person.email)
        .await
        .assert_invalid(&["email"]);
    assert_eq!(GroupMember::query().count().await?, 1);

    remove(&app, &admin, &group, &person).await.assert_redirect();
    assert!(!sees().await);
    remove(&app, &admin, &group, &person).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn only_a_confirmed_account_joins_and_never_the_administrator(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let unverified = User::factory().unverified().create().await?;
    let group = group_of(&[]).await?;

    for email in ["", "nobody@example.org", &unverified.email, &admin.email] {
        add(&app, &admin, &group, email).await.assert_invalid(&["email"]);
    }
    assert_eq!(GroupMember::query().count().await?, 0);
    assert_eq!(AccessLog::query().count().await?, 0);

    Ok(())
}

/// Every way in which a group can reach a dataset, and those that lead nowhere.
#[laravel::test]
async fn owners_see_who_joined_a_group_that_reaches_their_dataset(app: Application) -> laravel::Result<()> {
    let (admin, owner, person) = (administrator().await?, user().await?, user().await?);
    let group = group_of(&[]).await?;

    let granted = dataset_of(&owner).await?;
    grant_group(&granted, &group, in_days(1)).await?;
    let (ended, other, photos) = (
        dataset_of(&owner).await?,
        dataset_of(&owner).await?,
        dataset_of(&owner).await?,
    );
    grant_group(&ended, &group, in_days(-1)).await?;
    grant_group(&other, &group_of(&[]).await?, None).await?;
    let mut photos = photos;
    update!(photos {
        kind: DatasetKind::Images
    })
    .await?;
    grant_group(&photos, &group, None).await?;

    let mut in_projects = Vec::new();
    for (access, agreed, until, expected) in [
        (ProjectAccess::Shared, Some(AgreedAccess::Shared), 1, true),
        (ProjectAccess::Shared, None, 1, false),
        (ProjectAccess::Private, Some(AgreedAccess::Shared), 1, false),
        (ProjectAccess::Shared, Some(AgreedAccess::Shared), -1, false),
    ] {
        let project = project_of(&owner, access).await?;
        member_group(&project, &group, Role::Viewer, in_days(until)).await?;
        let mut dataset = dataset_of(&owner).await?;
        update!(dataset {
            project_id: project.id,
            agreed_access: agreed,
        })
        .await?;
        in_projects.push((dataset, expected));
    }

    // The administrator learns how many, and nothing else.
    let page = app.get(format!("/admin/groups/{}", group.id)).acting_as(&admin).await;
    page.assert_inertia().equals("reaches", 2);
    assert!(!page.text().contains(&granted.title));
    assert!(!page.text().contains(&granted.id.to_string()));

    add(&app, &admin, &group, &person.email).await.assert_valid(&[]);

    let line = json!({
        "by": admin.name_and_address(), "kind": "member_added", "group": group.name, "person": person.name, "email": person.email,
    });
    let seen = changes(&app, &owner, &granted).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["details"], line);
    for (dataset, expected) in in_projects {
        let seen = changes(&app, &owner, &dataset).await;
        assert_eq!(seen.len(), usize::from(expected));
    }
    for dataset in [&ended, &other, &photos] {
        assert!(changes(&app, &owner, dataset).await.is_empty());
    }

    Ok(())
}

#[laravel::test]
async fn owners_see_every_other_change_of_the_group(app: Application) -> laravel::Result<()> {
    let (admin, owner, person) = (administrator().await?, user().await?, user().await?);
    let group = group_of(&[&person]).await?;
    let dataset = dataset_of(&owner).await?;
    grant_group(&dataset, &group, None).await?;
    let url = format!("/admin/groups/{}", group.id);

    remove(&app, &admin, &group, &person).await.assert_redirect();
    app.patch(&url).form([("name", "Water")]).acting_as(&admin).await;
    // Saving the same name again is no change.
    app.patch(&url).form([("name", "Water")]).acting_as(&admin).await;
    app.delete(&url).acting_as(&admin).await.assert_redirect();
    assert_eq!(Grant::query().count().await?, 0);

    let seen: Vec<_> = changes(&app, &owner, &dataset)
        .await
        .into_iter()
        .map(|line| line["details"].clone())
        .collect();
    assert_eq!(
        seen,
        [
            json!({ "by": admin.name_and_address(), "kind": "group_deleted", "group": "Water" }),
            json!({ "by": admin.name_and_address(), "kind": "group_renamed", "group": "Water", "before": group.name }),
            json!({
                "by": admin.name_and_address(), "kind": "member_removed", "group": group.name, "person": person.name,
                "email": person.email,
            }),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn each_change_has_a_line_of_its_own_in_the_log(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let admin = administrator().await?;
    let group = group_of(&[]).await?;
    grant_group(&people.dataset, &group, None).await?;
    for _ in 0..2 {
        let person = user().await?;
        add(&app, &admin, &group, &person.email).await.assert_valid(&[]);
        remove(&app, &admin, &group, &person).await.assert_redirect();
    }

    assert_eq!(changes(&app, &people.owner, &people.dataset).await.len(), 4);
    let rows = AccessLog::query()
        .filter(AccessLog::action.eq(Action::GroupChange))
        .get()
        .await?;
    assert!(rows.iter().all(|row| row.user_id == Some(admin.id)));

    Ok(())
}

/// Someone may have joined before the group could open anything, when there was no log to write that to. So what they do
/// says who added them, also once the group is gone.
#[laravel::test]
async fn what_people_in_a_group_do_names_who_added_them(app: Application) -> laravel::Result<()> {
    let (admin, owner, person) = (administrator().await?, user().await?, user().await?);
    let group = group_of(&[]).await?;
    add(&app, &admin, &group, &person.email).await.assert_valid(&[]);
    let mut dataset = dataset_of(&owner).await?;
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    member_group(&project, &group, Role::Viewer, None).await?;
    update!(dataset {
        project_id: project.id,
        agreed_access: AgreedAccess::Shared,
    })
    .await?;
    let version = version_with(
        &app,
        &dataset,
        "a.tif",
        std::path::Path::new("../tests/data/elevation-float32.tif"),
    );
    let version = version.await?;

    for url in [
        format!("/datasets/{}", dataset.id),
        format!("/versions/{}/download", version.id),
    ] {
        app.get(url).acting_as(&person).await.assert_ok();
    }
    app.delete(format!("/admin/groups/{}", group.id))
        .acting_as(&admin)
        .await
        .assert_redirect();
    User::query().filter(User::id.eq(admin.id)).delete().await?;

    let page = app.get(format!("/datasets/{}/log", dataset.id)).acting_as(&owner).await;
    let lines = page.assert_inertia().page().props["entries"]["data"].clone();
    let through = json!({ "by": admin.name_and_address(), "kind": "through_group", "group": group.name });
    for action in ["open", "download"] {
        let line = lines
            .as_array()
            .expect("a list")
            .iter()
            .find(|line| line["action"] == action);
        let line = line.expect("a line");
        assert_eq!((&line["name"], &line["details"]), (&json!(person.name), &through));
    }

    Ok(())
}

/// A group that cannot open the dataset has nothing to do with a visit.
#[laravel::test]
async fn a_visit_names_no_group_that_does_not_lead_there(app: Application) -> laravel::Result<()> {
    let (admin, owner, person) = (administrator().await?, user().await?, user().await?);
    let group = group_of(&[]).await?;
    add(&app, &admin, &group, &person.email).await.assert_valid(&[]);
    let dataset = dataset_of(&owner).await?;
    grant_group(&dataset, &group, in_days(-1)).await?;
    grant(&dataset, &person, None).await?;

    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&person)
        .await
        .assert_ok();
    assert_eq!(AccessLog::query().first_or_fail().await?.details, None);

    Ok(())
}

/// The record must not change when the administrator does, or closes their account.
#[laravel::test]
async fn the_record_keeps_the_name_of_an_administrator_who_is_gone(app: Application) -> laravel::Result<()> {
    let (admin, owner, person) = (administrator().await?, user().await?, user().await?);
    let group = group_of(&[]).await?;
    let dataset = dataset_of(&owner).await?;
    grant_group(&dataset, &group, None).await?;
    add(&app, &admin, &group, &person.email).await.assert_valid(&[]);
    User::query().filter(User::id.eq(admin.id)).delete().await?;

    let seen = changes(&app, &owner, &dataset).await;
    assert_eq!(seen[0]["details"]["by"], admin.name_and_address().as_str());

    Ok(())
}
