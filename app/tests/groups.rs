//! Sharing with groups. `access_levels.rs` checks what people in a group see in each situation.
mod support;

use app::models::{Dataset, Grant, Group, GroupMember, Project, ProjectAccess, ProjectMember, Role, User};
use app::services::tokens::Holder;
use laravel::model::create;
use laravel::testing::prelude::*;
use support::assistants::token;
use support::{dataset_of, grant, grant_group, group_of, in_days, join, member, member_group, project_of, staff, user};

async fn sees(app: &Application, person: &User, dataset: &Dataset) -> bool {
    let status = app
        .get(format!("/datasets/{}", dataset.id))
        .acting_as(person)
        .await
        .status();
    assert!(status == 200 || status == 404, "{status}");

    status == 200
}

fn share(app: &Application, owner: &User, dataset: &Dataset, group: &str) -> laravel::testing::TestRequest {
    app.post(format!("/datasets/{}/grants", dataset.id))
        .form([("group", group)])
        .acting_as(owner)
}

fn add(app: &Application, owner: &User, project: &Project, group: &str) -> laravel::testing::TestRequest {
    app.post(format!("/projects/{}/members", project.id))
        .form([("group", group), ("role", "viewer")])
        .acting_as(owner)
}

#[laravel::test]
async fn joining_and_leaving_a_group_counts_from_the_next_request(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let group = group_of(&[&owner]).await?;
    share(&app, &owner, &dataset, &group.name).await.assert_valid(&[]);
    assert!(!sees(&app, &person, &dataset).await);

    let membership = join(&group, &person).await?;
    assert!(sees(&app, &person, &dataset).await);

    membership.delete().await?;
    assert!(!sees(&app, &person, &dataset).await);

    Ok(())
}

#[laravel::test]
async fn deleting_a_group_ends_what_it_was_given(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    let group = group_of(&[&person]).await?;
    grant_group(&dataset, &group, None).await?;
    member_group(&project, &group, Role::Viewer, None).await?;
    assert!(sees(&app, &person, &dataset).await);

    group.delete().await?;
    assert!(!sees(&app, &person, &dataset).await);
    let project = format!("/projects/{}", project.id);
    app.get(project).acting_as(&person).await.assert_not_found();
    assert_eq!(Grant::query().count().await?, 0);
    assert_eq!(ProjectMember::query().count().await?, 0);
    assert_eq!(GroupMember::query().count().await?, 0);

    Ok(())
}

/// Someone can have access in two ways, and one that has ended does not take the other away.
#[laravel::test]
async fn either_way_in_is_enough(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for (own, through_group, expected) in [(-1, 1, true), (1, -1, true), (-1, -1, false)] {
        let person = user().await?;
        let dataset = dataset_of(&owner).await?;
        let group = group_of(&[&person]).await?;
        grant(&dataset, &person, in_days(own)).await?;
        grant_group(&dataset, &group, in_days(through_group)).await?;
        assert_eq!(sees(&app, &person, &dataset).await, expected, "{own} {through_group}");

        let project = project_of(&owner, ProjectAccess::Shared).await?;
        member(&project, &person, Role::Viewer, in_days(own)).await?;
        member_group(&project, &group, Role::Viewer, in_days(through_group)).await?;
        let page = app.get(format!("/projects/{}", project.id)).acting_as(&person).await;
        assert_eq!(page.status() == 200, expected, "project {own} {through_group}");
    }

    Ok(())
}

#[laravel::test]
async fn a_group_of_others_answers_like_one_that_does_not_exist(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    let own = group_of(&[&owner]).await?;
    let others = group_of(&[&user().await?]).await?;

    let refused = share(&app, &owner, &dataset, &others.name).await;
    let missing = share(&app, &owner, &dataset, "No such group").await;
    refused.assert_invalid(&["group"]);
    assert_eq!(refused.session("errors"), missing.session("errors"));
    let refused = add(&app, &owner, &project, &others.name).await;
    let missing = add(&app, &owner, &project, "No such group").await;
    refused.assert_invalid(&["group"]);
    assert_eq!(refused.session("errors"), missing.session("errors"));
    assert_eq!(Grant::query().count().await?, 0);
    assert_eq!(ProjectMember::query().count().await?, 0);

    for (page, prop) in [
        (format!("/datasets/{}", dataset.id), "owner.groups"),
        (format!("/projects/{}", project.id), "groups"),
    ] {
        let page = app.get(page).acting_as(&owner).await;
        page.assert_inertia().equals(prop, json!([own.name]));
    }

    Ok(())
}

#[laravel::test]
async fn a_group_that_cannot_be_stored_is_refused(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    for name in ["a\0b", &"x".repeat(256)] {
        share(&app, &owner, &dataset, name).await.assert_invalid(&["group"]);
        add(&app, &owner, &project, name).await.assert_invalid(&["group"]);
    }

    Ok(())
}

#[laravel::test]
async fn a_script_shares_with_a_group_and_ends_that(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let group = group_of(&[&owner, &person]).await?;
    let token = token(&owner, Holder::Script).await?;
    let url = format!("/api/datasets/{}/grants", dataset.id);

    let listed = app
        .post(&url)
        .json(json!({ "group": group.name }))
        .token(token.plain_text())
        .await;
    listed.assert_ok();
    let listed = listed.json()[0].clone();
    assert_eq!((&listed["name"], &listed["email"]), (&json!(group.name), &json!(null)));
    assert!(sees(&app, &person, &dataset).await);

    app.delete(format!("{url}/{}", listed["id"]))
        .token(token.plain_text())
        .await
        .assert_no_content();
    assert!(!sees(&app, &person, &dataset).await);

    Ok(())
}

#[laravel::test]
async fn staff_share_with_every_group_as_long_as_they_are_staff(app: Application) -> laravel::Result<()> {
    let others = group_of(&[&user().await?]).await?;
    for (until, allowed) in [(1, true), (-1, false)] {
        let owner = staff(in_days(until), None).await?;
        let dataset = dataset_of(&owner).await?;
        let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(&owner).await;
        let offered = if allowed { json!([others.name]) } else { json!([]) };
        page.assert_inertia().equals("owner.groups", offered);

        let answer = share(&app, &owner, &dataset, &others.name).await;
        if allowed {
            answer.assert_valid(&[]);
        } else {
            answer.assert_invalid(&["group"]);
        }
    }

    Ok(())
}

#[laravel::test]
async fn only_the_owner_learns_about_the_groups(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let group = group_of(&[&owner, &person]).await?;
    let dataset = dataset_of(&owner).await?;
    grant_group(&dataset, &group, None).await?;
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    member_group(&project, &group, Role::Viewer, None).await?;

    for (page, prop, nothing) in [
        (format!("/datasets/{}", dataset.id), "owner", json!(null)),
        (format!("/projects/{}", project.id), "groups", json!([])),
    ] {
        let shown = app.get(&page).acting_as(&owner).await;
        assert!(shown.text().contains(&group.name), "{page}");
        let shown = app.get(&page).acting_as(&person).await;
        shown.assert_inertia().equals(prop, nothing);
        assert!(!shown.text().contains(&group.name), "{page}");
    }

    Ok(())
}

#[laravel::test]
async fn the_end_date_of_a_group_changes_and_its_access_is_taken_back(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let group = group_of(&[&owner, &person]).await?;
    let url = format!("/datasets/{}/grants", dataset.id);
    let end = in_days(3).expect("a date").to_string();

    app.post(&url)
        .form([("group", group.name.as_str()), ("expires_at", &end)])
        .acting_as(&owner)
        .await
        .assert_valid(&[]);
    share(&app, &owner, &dataset, &group.name).await.assert_valid(&[]);
    let grants = Grant::query().get().await?;
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].expires_at, None);

    app.delete(format!("{url}/{}", grants[0].id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    assert!(!sees(&app, &person, &dataset).await);

    Ok(())
}

#[laravel::test]
async fn a_form_names_a_person_or_a_group(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let group = group_of(&[&owner]).await?;
    let dataset = dataset_of(&owner).await?;
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    for url in [
        format!("/datasets/{}/grants", dataset.id),
        format!("/datasets/{}/invitations", dataset.id),
        format!("/projects/{}/members", project.id),
    ] {
        for (email, group) in [("", ""), (person.email.as_str(), group.name.as_str())] {
            app.post(&url)
                .form([("email", email), ("group", group), ("role", "viewer")])
                .acting_as(&owner)
                .await
                .assert_invalid(&["email"]);
        }
    }
    let invited = app
        .post(format!("/datasets/{}/invitations", dataset.id))
        .form([("group", group.name.as_str())])
        .acting_as(&owner)
        .await;
    invited.assert_invalid(&["email"]);
    assert_eq!(Grant::query().count().await?, 0);

    Ok(())
}

/// A contributor puts their own datasets into the project, also if they are one through a group.
#[laravel::test]
async fn a_group_can_contribute(app: Application) -> laravel::Result<()> {
    let (owner, person) = (user().await?, user().await?);
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    let group = group_of(&[&person]).await?;
    let dataset = dataset_of(&person).await?;
    let offered = || async {
        let page = app
            .get(format!("/datasets/{}/project", dataset.id))
            .acting_as(&person)
            .await;
        page.text().contains(&project.id.to_string())
    };

    let member = member_group(&project, &group, Role::Viewer, None).await?;
    assert!(!offered().await);
    member.delete().await?;
    member_group(&project, &group, Role::Contributor, None).await?;
    assert!(offered().await);

    Ok(())
}

#[laravel::test]
async fn the_database_refuses_a_grant_to_nobody_or_to_both(app: Application) -> laravel::Result<()> {
    let _app = app;
    let person = user().await?;
    let dataset = dataset_of(&person).await?;
    let group: Group = group_of(&[]).await?;
    for (user_id, group_id) in [(None, None), (Some(person.id), Some(group.id))] {
        let stored = laravel::db::transaction(async |_| {
            create!(Grant {
                dataset_id: dataset.id,
                user_id: user_id,
                group_id: group_id,
            })
            .await
        })
        .await;
        assert!(stored.is_err());
    }

    Ok(())
}
