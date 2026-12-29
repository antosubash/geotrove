mod support;

use app::mail::HeldBackEmail;
use app::models::{AgreedAccess, Dataset, DatasetKind, Project, ProjectAccess, ProjectMember, Role, User};
use app::policies::Visitor;
use app::services::tokens::Holder;
use laravel::mail;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::assistants::token;
use support::levels::{Right, open, project_levels};
use support::{People, dataset_of, in_days, member, people, project_of, user};

async fn members(project: &Project) -> laravel::Result<Vec<ProjectMember>> {
    ProjectMember::query()
        .filter(ProjectMember::project_id.eq(project.id))
        .get()
        .await
}

async fn set_access(project: &Project, access: ProjectAccess) -> laravel::Result<()> {
    let mut project = Project::find_or_fail(project.id).await?;
    update!(project { access: access }).await
}

/// The page of a project as one person gets it.
async fn page(app: &Application, project: &Project, person: Option<&User>) -> Value {
    let request = app.get(format!("/projects/{}", project.id));
    let response = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };
    serde_json::to_value(&response.assert_ok().assert_inertia().page().props).expect("JSON")
}

#[laravel::test]
async fn the_levels_of_projects_list_everyone(app: Application) -> laravel::Result<()> {
    let _app = app;
    let people = people().await?;
    for (access, rights) in project_levels() {
        for (who, _) in people.everyone() {
            assert!(rights.contains_key(who), "access-projects.json, {access}: {who}");
            assert_eq!(
                rights[who] == Right::Manage,
                who == "project owner",
                "{access}: only the owner manages, not: {who}"
            );
        }
        assert_eq!(rights["unverified account"], rights["guest"], "{access}");
        assert_eq!(rights["disabled account with a grant"], rights["guest"], "{access}");
        assert_eq!(rights["administrator"], rights["stranger"], "{access}");
        assert_eq!(rights["another administrator"], rights["stranger"], "{access}");
    }

    Ok(())
}

#[laravel::test]
async fn assistants_see_only_public_projects_and_change_none(app: Application) -> laravel::Result<()> {
    let _app = app;
    let people = people().await?;
    let mut assistants = Vec::new();
    for who in ["project owner", "staff"] {
        let person = people.named(who);
        let token = token(person, Holder::Assistant).await?;
        assistants.push(Visitor::with_token(person.clone(), token.token()));
    }

    for (access, visitor) in [
        ProjectAccess::Private,
        ProjectAccess::Shared,
        ProjectAccess::Internal,
        ProjectAccess::Public,
    ]
    .into_iter()
    .flat_map(|access| assistants.iter().map(move |visitor| (access, visitor)))
    {
        set_access(&people.project, access).await?;
        let this = Project::id.eq(people.project.id);
        let sees = Project::query()
            .filter(this.clone() & Project::visible_to(visitor))
            .exists()
            .await?;
        let manages = Project::query()
            .filter(this & Project::managed_by(visitor))
            .exists()
            .await?;
        assert_eq!(sees, access == ProjectAccess::Public, "{access:?}");
        assert!(!manages, "{access:?}");
    }

    Ok(())
}

#[laravel::test]
async fn a_new_project_is_private(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    app.post("/projects").form([("name", "Rivers")]).acting_as(&owner).await;
    let project = Project::query()
        .filter(Project::owner_id.eq(owner.id))
        .first_or_fail()
        .await?;
    assert_eq!(project.name, "Rivers");
    assert_eq!(project.access, ProjectAccess::Private);

    let list = app.get("/projects").acting_as(&owner).await.assert_inertia();
    list.equals("projects.0.name", "Rivers");
    let list = app.get("/projects").acting_as(&user().await?).await.assert_inertia();
    list.equals("projects", json!([]));

    Ok(())
}

#[laravel::test]
async fn the_list_holds_the_projects_someone_belongs_to(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    for (access, listed_for) in [
        (ProjectAccess::Private, vec!["project owner"]),
        (
            ProjectAccess::Shared,
            vec![
                "project owner",
                "project member",
                "project contributor",
                "project member through a group",
            ],
        ),
        // Staff may open it, but they are not in it.
        (
            ProjectAccess::Internal,
            vec![
                "project owner",
                "project member",
                "project contributor",
                "project member through a group",
            ],
        ),
        // Nobody else finds a public one here, or the list would hold every public project there is.
        (
            ProjectAccess::Public,
            vec![
                "project owner",
                "project member",
                "project contributor",
                "project member through a group",
            ],
        ),
    ] {
        set_access(&people.project, access).await?;
        for who in [
            "project owner",
            "project member",
            "project contributor",
            "project member through a group",
            "former project contributor",
            "stranger",
            "staff",
            "owner",
        ] {
            let response = app.get("/projects").acting_as(people.named(who)).await;
            let listed = response.text().contains(&people.project.id.to_string());
            assert_eq!(listed, listed_for.contains(&who), "{who} {access:?}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn the_page_and_its_count_leave_out_what_someone_may_not_see(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut hidden = dataset_of(&user().await?).await?;
    update!(hidden {
        project_id: Some(people.project.id),
        title: "Held back",
    })
    .await?;
    let titles = |props: &Value| -> Vec<String> {
        props["datasets"]["data"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|dataset| dataset["title"].as_str().expect("a title").to_owned())
            .collect()
    };

    open(&people, Some(AgreedAccess::Shared), Some(ProjectAccess::Public)).await?;
    let shown = page(&app, &people.project, Some(people.named("project member"))).await;
    assert_eq!(titles(&shown), [people.dataset.title.as_str()]);
    assert_eq!(shown["datasets"]["total"], 1);
    // Not even the owner of the project learns that there is another.
    let shown = page(&app, &people.project, Some(people.named("project owner"))).await;
    assert_eq!(shown["datasets"]["total"], 1);
    assert!(!shown.to_string().contains("Held back"));
    let shown = page(&app, &people.project, None).await;
    assert_eq!(shown["datasets"]["total"], 0);
    assert!(!shown.to_string().contains(&people.dataset.title));

    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Public)).await?;
    let shown = page(&app, &people.project, None).await;
    assert_eq!(titles(&shown), [people.dataset.title.as_str()]);

    Ok(())
}

#[laravel::test]
async fn only_the_owner_of_a_project_learns_who_its_members_are(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    set_access(&people.project, ProjectAccess::Public).await?;
    let contributor = people.named("project contributor");

    let shown = page(&app, &people.project, Some(people.named("project owner"))).await;
    assert!(shown.to_string().contains(&contributor.email));
    for who in [Some(people.named("project member")), Some(&people.owner), None] {
        let shown = page(&app, &people.project, who).await;
        assert_eq!(shown["members"], json!([]));
        assert!(!shown.to_string().contains(&contributor.name));
    }

    Ok(())
}

#[laravel::test]
async fn the_owner_renames_a_project_and_opens_it(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let owner = people.named("project owner");
    let url = format!("/projects/{}", people.project.id);
    let change = |name: &str, access: &str| {
        app.patch(&url)
            .form([("name", name), ("access", access)])
            .acting_as(owner)
    };

    change("Glaciers", "public").await.assert_redirect_to(&url);
    let project = Project::find_or_fail(people.project.id).await?;
    assert_eq!(
        (project.name.as_str(), project.access),
        ("Glaciers", ProjectAccess::Public)
    );

    change("", "public").await.assert_invalid(&["name"]);
    change(&"x".repeat(256), "public").await.assert_invalid(&["name"]);
    change("a\0b", "public").await.assert_invalid(&["name"]);
    change("Glaciers", "everyone").await.assert_invalid(&["access"]);

    app.patch(&url).form([("access", "private")]).acting_as(owner).await;
    // From a page that still shows it as public.
    app.patch(&url).form([("name", "Rivers")]).acting_as(owner).await;
    let project = Project::find_or_fail(people.project.id).await?;
    assert_eq!(
        (project.name.as_str(), project.access),
        ("Rivers", ProjectAccess::Private)
    );

    Ok(())
}

#[laravel::test]
async fn closing_a_project_counts_at_once(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Public)).await?;
    let dataset = format!("/datasets/{}", people.dataset.id);
    app.get(&dataset).await.assert_ok();

    app.patch(format!("/projects/{}", people.project.id))
        .form([("name", "Alpine water"), ("access", "private")])
        .acting_as(people.named("project owner"))
        .await;

    app.get(&dataset).await.assert_not_found();
    app.get(&dataset)
        .acting_as(people.named("project member"))
        .await
        .assert_not_found();

    Ok(())
}

fn add(app: &Application, people: &People, fields: &[(&str, &str)]) -> laravel::testing::TestRequest {
    app.post(format!("/projects/{}/members", people.project.id))
        .form(fields.to_vec())
        .acting_as(people.named("project owner"))
}

#[laravel::test]
async fn the_owner_adds_changes_and_removes_a_member(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let person = people.named("stranger");
    let find = || async {
        ProjectMember::query()
            .filter(ProjectMember::project_id.eq(people.project.id) & ProjectMember::user_id.eq(person.id))
            .first()
            .await
    };
    let page = format!("/projects/{}", people.project.id);

    let email = person.email.to_uppercase();
    add(&app, &people, &[("email", &email), ("role", "viewer")])
        .await
        .assert_valid(&[]);
    let added = find().await?.expect("a member");
    assert_eq!((added.role, added.expires_at), (Role::Viewer, None));
    app.get(&page).acting_as(person).await.assert_ok();

    let end = in_days(3).expect("a date").to_string();
    add(
        &app,
        &people,
        &[("email", &person.email), ("role", "contributor"), ("expires_at", &end)],
    )
    .await
    .assert_valid(&[]);
    let changed = find().await?.expect("a member");
    assert_eq!((changed.id, changed.role), (added.id, Role::Contributor));
    assert!(changed.expires_at.is_some());

    app.delete(format!("{page}/members/{}", added.id))
        .acting_as(people.named("project owner"))
        .await
        .assert_redirect();
    assert!(find().await?.is_none());
    app.get(&page).acting_as(person).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_wrong_member_is_refused(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let before = members(&people.project).await?.len();
    let owner = &people.named("project owner").email;
    let person = &people.named("stranger").email;
    let unverified = &people.named("unverified account").email;
    let over = in_days(-1).expect("a date").to_string();

    let unknown = add(&app, &people, &[("email", "nobody@example.org"), ("role", "viewer")]).await;
    let unconfirmed = add(&app, &people, &[("email", unverified), ("role", "viewer")]).await;
    // Nobody learns who has started to register.
    assert_eq!(unknown.session("errors"), unconfirmed.session("errors"));
    unknown.assert_invalid(&["email"]);

    for (fields, wrong) in [
        (vec![("email", owner.as_str()), ("role", "viewer")], "email"),
        (vec![("email", person), ("role", "owner")], "role"),
        (vec![("email", person)], "role"),
        (
            vec![("email", person), ("role", "viewer"), ("expires_at", &over)],
            "expires_at",
        ),
    ] {
        add(&app, &people, &fields).await.assert_invalid(&[wrong]);
    }
    assert_eq!(members(&people.project).await?.len(), before);

    Ok(())
}

#[laravel::test]
async fn a_member_of_another_project_is_not_found(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let other = project_of(&user().await?, ProjectAccess::Shared).await?;
    let theirs = member(&other, &user().await?, Role::Viewer, in_days(1)).await?;

    app.delete(format!("/projects/{}/members/{}", people.project.id, theirs.id))
        .acting_as(people.named("project owner"))
        .await
        .assert_not_found();
    assert_eq!(members(&other).await?.len(), 1);

    Ok(())
}

/// Otherwise a dataset that was agreed to be public, but that its project kept to its members, would open to everyone.
#[laravel::test]
async fn deleting_a_project_holds_its_datasets_back_and_tells_their_owners(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let people = people().await?;
    let owner = people.named("project owner");
    open(&people, Some(AgreedAccess::Public), Some(ProjectAccess::Shared)).await?;
    let mut second = dataset_of(&people.owner).await?;
    update!(second {
        project_id: Some(people.project.id),
        title: "Second",
    })
    .await?;
    let mut dated = dataset_of(owner).await?;
    update!(dated {
        project_id: Some(people.project.id),
        public_from: in_days(1),
    })
    .await?;
    let mut own = dataset_of(owner).await?;
    update!(own {
        project_id: Some(people.project.id),
        agreed_access: Some(AgreedAccess::Shared),
    })
    .await?;
    let mut elsewhere = dataset_of(&people.owner).await?;
    update!(elsewhere {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;

    app.delete(format!("/projects/{}", people.project.id))
        .acting_as(owner)
        .await
        .assert_redirect_to("/projects");

    assert!(Project::find(people.project.id).await?.is_none());
    for id in [people.dataset.id, second.id, own.id, dated.id] {
        let dataset = Dataset::find_or_fail(id).await?;
        assert_eq!(dataset.public_from, None);
        assert_eq!((dataset.project_id, dataset.agreed_access), (None, None));
    }
    let elsewhere = Dataset::find_or_fail(elsewhere.id).await?;
    assert_eq!(elsewhere.agreed_access, Some(AgreedAccess::Public));
    app.get(format!("/datasets/{}", people.dataset.id))
        .await
        .assert_not_found();

    // One email for each owner, and none for whoever deleted it.
    let sent = mail.queued::<HeldBackEmail>();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].has_to(&people.owner.email));
    assert_eq!(sent[0].mailable().titles, ["Second", people.dataset.title.as_str()]);

    Ok(())
}

/// The one email also has to fit a collection of photos, alone or beside datasets.
#[laravel::test]
async fn the_email_about_held_back_data_does_not_call_a_collection_a_dataset(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let people = people().await?;
    let mut held = people.dataset.clone();
    update!(held {
        kind: DatasetKind::Images,
        project_id: Some(people.project.id),
        agreed_access: Some(AgreedAccess::Shared),
    })
    .await?;
    let owner = people.named("project owner");

    app.delete(format!("/projects/{}", people.project.id))
        .acting_as(owner)
        .await
        .assert_redirect_to("/projects");

    let sent = mail.queued::<HeldBackEmail>();
    assert_eq!(sent[0].subject(), "Your data is held back");
    let text = sent[0].html().expect("a page");
    assert!(!text.contains(" dataset"), "{text}");

    Ok(())
}

/// Their owner agreed to show them to the members, and still does.
#[laravel::test]
async fn removing_a_contributor_leaves_their_datasets_in_the_project(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let contributor = people.named("project contributor");
    let mut theirs = dataset_of(contributor).await?;
    update!(theirs {
        project_id: Some(people.project.id),
        agreed_access: Some(AgreedAccess::Shared),
    })
    .await?;
    let row = ProjectMember::query()
        .filter(ProjectMember::user_id.eq(contributor.id))
        .first_or_fail()
        .await?;

    app.delete(format!("/projects/{}/members/{}", people.project.id, row.id))
        .acting_as(people.named("project owner"))
        .await;

    app.get(format!("/datasets/{}", theirs.id))
        .acting_as(people.named("project member"))
        .await
        .assert_ok();

    Ok(())
}
