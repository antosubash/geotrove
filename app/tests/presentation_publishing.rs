//! Publishing and taking down maps, stories and dashboards, and what becomes of them when something else goes.
mod support;

use app::models::{
    AgreedAccess, Dataset, DatasetDeletion, DatasetVersion, Presentation, PresentationKind, Project, ProjectAccess,
    ProjectMember, Role,
};
use app::policies::Visitor;
use app::services::large_files::LargeFiles;
use app::services::{accounts, deletions, presentations, projects};
use app::settings::{self, Reviewers};
use laravel::feature;
use laravel::model::{create, update};
use laravel::queue;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::presentations::{KINDS, case, content_with, draft_by, noted, now, publish, publish_in, save, vector_of};
use support::{dataset_of, grant, group_of, member, project_of, user};

#[laravel::test]
async fn publishing_shows_the_draft_as_it_is_then(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let project = project_of(&it.author, ProjectAccess::Public).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": it.version.id }] });
    save(&app, &it.made, &it.author, 0, &content).await.assert_ok();
    assert_eq!(noted(&it.made).await?, [(it.version.id, true, false)]);

    publish(&app, &it.made, &it.author, project.id, 1)
        .await
        .assert_redirect_to(format!("/presentations/{}", it.made.id));
    let stored = now(&it.made).await?;
    assert_eq!((stored.project_id, stored.for_everyone), (Some(project.id), true));
    assert_eq!(noted(&it.made).await?, [(it.version.id, true, true)]);

    // What readers see changes only with the next publishing.
    save(&app, &it.made, &it.author, 1, &json!({ "title": "Snow" }))
        .await
        .assert_ok();
    let page = app.get(format!("/presentations/{}", it.made.id)).await;
    page.assert_inertia().equals("content.title", "Rain");
    assert!(!page.text().contains("Snow"));
    assert_eq!(noted(&it.made).await?, [(it.version.id, false, true)]);
    publish(&app, &it.made, &it.author, project.id, 2)
        .await
        .assert_valid(&[]);
    let page = app.get(format!("/presentations/{}", it.made.id)).await;
    page.assert_inertia().equals("content.title", "Snow");
    assert_eq!(noted(&it.made).await?, []);

    app.delete(format!("/presentations/{}/publish", it.made.id))
        .acting_as(&it.author)
        .await;
    app.get(format!("/presentations/{}", it.made.id))
        .await
        .assert_not_found();
    let stored = now(&it.made).await?;
    assert_eq!(stored.draft["title"], "Snow");
    assert!(stored.project_id.is_none() && stored.published_at.is_none() && !stored.for_everyone);

    app.delete(format!("/presentations/{}", it.made.id))
        .acting_as(&it.author)
        .await;
    assert!(Presentation::find(it.made.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn publishing_needs_the_project_the_revision_and_a_yes(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let someone = user().await?;
    let theirs = project_of(&someone, ProjectAccess::Public).await?;
    let viewed = project_of(&someone, ProjectAccess::Shared).await?;
    member(&viewed, &it.author, Role::Viewer, None).await?;
    let ended = project_of(&someone, ProjectAccess::Shared).await?;
    member(&ended, &it.author, Role::Contributor, support::in_days(-1)).await?;
    let private = project_of(&someone, ProjectAccess::Private).await?;
    member(&private, &it.author, Role::Contributor, None).await?;
    let missing = laravel::str::uuid7();

    let errors = |answer: &TestResponse| format!("{:?}", answer.session("errors")).replace("Some", "");
    let expected = publish(&app, &it.made, &it.author, missing, 0).await;
    expected.assert_invalid(&["project"]);
    for project in [&theirs, &viewed, &ended, &private] {
        let answer = publish(&app, &it.made, &it.author, project.id, 0).await;
        assert_eq!(
            errors(&answer),
            errors(&expected),
            "a hidden project answers like a missing one"
        );
    }

    let open = project_of(&someone, ProjectAccess::Shared).await?;
    let membership = member(&open, &it.author, Role::Contributor, None).await?;
    publish(&app, &it.made, &it.author, open.id, 7)
        .await
        .assert_invalid(&["revision"]);
    app.post(format!("/presentations/{}/publish", it.made.id))
        .json(json!({ "project": open.id, "revision": 0 }))
        .acting_as(&it.author)
        .await
        .assert_invalid(&["confirmed"]);
    assert!(now(&it.made).await?.published.is_none());
    publish(&app, &it.made, &it.author, open.id, 0).await.assert_valid(&[]);

    // Leaving takes nothing down. The author can still do that, but not publish again.
    membership.delete().await?;
    app.get(format!("/presentations/{}", it.made.id))
        .acting_as(&someone)
        .await
        .assert_ok();
    publish(&app, &it.made, &it.author, open.id, 0)
        .await
        .assert_invalid(&["project"]);
    app.delete(format!("/presentations/{}/publish", it.made.id))
        .acting_as(&it.author)
        .await
        .assert_redirect_to(format!("/presentations/{}/edit", it.made.id));

    Ok(())
}

#[laravel::test]
async fn the_page_names_what_readers_will_miss(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let project = project_of(&it.author, ProjectAccess::Shared).await?;
    let other = project_of(&it.author, ProjectAccess::Shared).await?;
    let everyone = project_of(&it.author, ProjectAccess::Public).await?;
    let private = project_of(&it.author, ProjectAccess::Private).await?;
    let lent = dataset_of(&user().await?).await?;

    let open = async |agreed: Option<AgreedAccess>, project: Option<Uuid>| -> laravel::Result<DatasetVersion> {
        let mut dataset = dataset_of(&it.author).await?;
        update!(dataset {
            agreed_access: agreed,
            project_id: project
        })
        .await?;
        vector_of(&dataset).await
    };
    let public = open(Some(AgreedAccess::Public), None).await?;
    let here = open(Some(AgreedAccess::Shared), Some(project.id)).await?;
    let elsewhere = open(Some(AgreedAccess::Shared), Some(other.id)).await?;
    let mut unreleased = open(Some(AgreedAccess::Public), None).await?;
    update!(unreleased { released_at: None }).await?;
    let mut withdrawn = open(Some(AgreedAccess::Public), None).await?;
    update!(withdrawn {
        withdrawn_at: laravel::now()
    })
    .await?;
    let gone = vector_of(&lent).await?;
    let layers: Vec<_> = [&public, &here, &elsewhere, &unreleased, &withdrawn, &gone]
        .iter()
        .enumerate()
        .map(|(index, version)| {
            json!({ "id": index.to_string(), "version_id": version.id, "title": format!("Layer {index}") })
        })
        .collect();
    let made = draft_by(
        &it.author,
        PresentationKind::Map,
        &json!({ "title": "Rain", "layers": layers }),
    )
    .await?;

    let page = app
        .get(format!("/presentations/{}/publish", made.id))
        .acting_as(&it.author)
        .await;
    let page = page.assert_ok().assert_inertia();
    let listed = page.prop("projects").cloned().expect("the projects");
    let missing = |project: &Project| {
        let listed = listed.as_array().expect("a list");
        let of = listed
            .iter()
            .find(|one| one["id"] == json!(project.id))
            .expect("the project");
        of["missing"].clone()
    };
    assert_eq!(missing(&project), json!([2, 3, 4, 5]));
    assert_eq!(missing(&other), json!([1, 3, 4, 5]));
    assert_eq!(missing(&everyone), json!([1, 2, 3, 4, 5]));
    // Nobody but the author sees it there.
    assert_eq!(missing(&private), json!([3, 4, 5]));
    page.equals("used.2.titles", json!(["Layer 2"]))
        .equals("used.5.dataset", ());
    // Someone who was let in by name does not learn how far the owner opened the dataset.
    assert!(!page.prop("used").expect("the datasets").to_string().contains("seen_by"));

    Ok(())
}

/// The owner of the project ends the publishing and never sees the draft.
#[laravel::test]
async fn the_owner_of_the_project_takes_it_down(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    let mut made = now(&it.made).await?;
    publish_in(&mut made, &project).await?;

    app.delete(format!("/presentations/{}/publish", made.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to(format!("/projects/{}", project.id));
    let stored = now(&made).await?;
    assert!(stored.published.is_none());
    assert_eq!(stored.draft["title"], "Rain");
    app.get(format!("/presentations/{}", made.id))
        .acting_as(&owner)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_deleted_project_leaves_the_drafts(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": it.version.id }] });
    let mut made = draft_by(&it.author, PresentationKind::Map, &content).await?;
    publish_in(&mut made, &project).await?;

    // Its owner is told before how many go, and nobody else is.
    for (person, count) in [(&owner, 1), (&it.author, 0)] {
        let page = app.get(format!("/projects/{}", project.id)).acting_as(person).await;
        page.assert_inertia().equals("published", count);
    }
    projects::delete(&project).await?;
    let stored = now(&made).await?;
    assert_eq!(stored.draft, content);
    assert!(stored.published.is_none() && stored.project_id.is_none() && !stored.for_everyone);
    assert_eq!(noted(&made).await?, [(it.version.id, true, false)]);

    Ok(())
}

/// A style can hold values of its columns, so nothing of a deleted dataset stays anywhere.
#[laravel::test]
async fn a_deleted_dataset_leaves_every_content(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    for kind in KINDS {
        let it = case(kind).await?;
        let project = project_of(&it.author, ProjectAccess::Public).await?;
        let content = content_with(kind, it.version.id, "Salzburg");
        let mut made = draft_by(&it.author, kind, &content).await?;
        publish_in(&mut made, &project).await?;
        // One where only the published content still names it.
        let mut only_published = draft_by(&it.author, kind, &content).await?;
        publish_in(&mut only_published, &project).await?;
        update!(only_published {
            draft: json!({ "title": "Other" })
        })
        .await?;

        deletions::delete(&it.dataset).await?;
        for made in [&made, &only_published] {
            let stored = now(made).await?;
            assert_eq!(stored.revision, 1, "an open editor must not write it back");
            for content in [Some(&stored.draft), stored.published.as_ref()] {
                // The map of a dashboard is a part of its own, which only has this in its id.
                let text = content.expect("a content").to_string().replace("map-Salzburg", "");
                assert!(!text.contains("Salzburg"), "{kind:?}: {text}");
                assert!(!text.contains(&it.version.id.to_string()), "{kind:?}: {text}");
            }
            assert_eq!(noted(made).await?, []);
        }
        let late = save(&app, &made, &it.author, 0, &content).await;
        assert_eq!(late.status(), 409);
    }

    Ok(())
}

/// Restoring deletes the rows by a list, without the app. The hourly clean-up then removes what the contents still hold.
#[laravel::test]
async fn a_dataset_that_stays_deleted_after_a_restore_leaves_too(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let project = project_of(&it.author, ProjectAccess::Public).await?;
    let content = content_with(PresentationKind::Story, it.version.id, "Salzburg");
    let mut made = draft_by(&it.author, PresentationKind::Story, &content).await?;
    publish_in(&mut made, &project).await?;
    // The value of a filter can be any JSON, and is no version.
    let other = vector_of(&dataset_of(&it.author).await?).await?;
    let filters = [json!("x"), json!(it.version.id)]
        .map(|id| json!({ "column": "country", "is": "equal", "value": { "version_id": id } }));
    let content = json!({ "title": "Other", "sections": [{ "id": "a", "chart": {
        "id": "b", "version_id": other.id, "question": { "filters": filters },
    } }] });
    let untouched = draft_by(&it.author, PresentationKind::Story, &content).await?;
    create!(DatasetDeletion {
        dataset_id: it.dataset.id,
        version_id: Some(it.version.id),
        deleted_at: laravel::now(),
    })
    .await?;
    let id = it.version.id;
    laravel::db::query!("DELETE FROM dataset_versions WHERE id = {id}")
        .delete()
        .await?;

    // Until then it keeps nobody from anything.
    let visitor = Visitor::in_browser(Some(it.author.clone()));
    presentations::publish(&visitor, made.id, project.id, 0).await?;

    let files: laravel::container::Inject<LargeFiles> = app.resolve().await;
    deletions::clean(&files).await?;
    let stored = now(&made).await?;
    assert_eq!(stored.revision, 1);
    assert_eq!(now(&untouched).await?.revision, 0);
    for content in [&stored.draft, stored.published.as_ref().expect("published")] {
        assert!(!content.to_string().contains("Salzburg"), "{content}");
    }

    Ok(())
}

/// The owner of the project gets what is published, without what they may not open, for readers too.
#[laravel::test]
async fn a_closed_account_leaves_what_is_published(app: Application) -> laravel::Result<()> {
    let (author, owner) = (user().await?, user().await?);
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let someone = user().await?;
    let (hidden, shown) = (dataset_of(&someone).await?, dataset_of(&someone).await?);
    let (hidden, mut shown) = (vector_of(&hidden).await?, vector_of(&shown).await?);
    grant(&Dataset::find_or_fail(shown.dataset_id).await?, &owner, None).await?;
    let content = json!({ "title": "Rain", "layers": [
        { "id": "a", "version_id": hidden.id, "title": "Secret" }, { "id": "b", "version_id": shown.id },
    ] });
    // It can come back, so it is not lost for good.
    update!(shown {
        withdrawn_at: laravel::now()
    })
    .await?;
    let mut made = draft_by(&author, PresentationKind::Map, &content).await?;
    publish_in(&mut made, &project).await?;
    update!(made {
        draft: json!({ "title": "Unfinished" }),
        open_to_assistants: true,
        drafted_through: Some(7_i64),
    })
    .await?;
    let draft = draft_by(&author, PresentationKind::Map, &json!({ "title": "Never shown" })).await?;
    let mut others = Vec::new();
    for kind in [PresentationKind::Story, PresentationKind::Dashboard] {
        let mut made = draft_by(&author, kind, &content_with(kind, hidden.id, "Secret")).await?;
        publish_in(&mut made, &project).await?;
        others.push(made);
    }

    for (person, has_some) in [(&author, true), (&owner, false)] {
        let page = app.get("/account").acting_as(person).await;
        page.assert_inertia().equals("has_presentations", has_some);
    }
    assert!(accounts::close(&author).await?);
    assert!(Presentation::find(draft.id).await?.is_none());
    let stored = now(&made).await?;
    assert_eq!(stored.author_id, owner.id);
    assert_eq!(Some(&stored.draft), stored.published.as_ref());
    assert_eq!(stored.draft["title"], "Rain");
    assert!(!stored.draft.to_string().contains("Secret"));
    assert_eq!(stored.draft["layers"][0]["version_id"], json!(shown.id));
    assert!(!stored.open_to_assistants && stored.drafted_through.is_none());
    assert_eq!(noted(&made).await?, [(shown.id, true, true)]);
    assert!(stored.project_id.is_some());
    // No empty section or map tells the new author that something was there.
    let (story, board) = (now(&others[0]).await?.draft, now(&others[1]).await?.draft);
    assert_eq!(story["sections"].as_array().map(Vec::len), Some(1), "{story}");
    assert_eq!(board["tiles"].as_array().map(Vec::len), Some(1), "{board}");

    Ok(())
}

#[laravel::test]
async fn a_disabled_author_leaves_it_published(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let project = project_of(&user().await?, ProjectAccess::Public).await?;
    let mut made = now(&it.made).await?;
    publish_in(&mut made, &project).await?;
    accounts::disable(&it.author).await?;
    let page = app.get(format!("/presentations/{}", made.id)).await;
    page.assert_ok()
        .assert_inertia()
        .equals("presentation.author", it.author.name.as_str());

    Ok(())
}

/// While a group reviews what everyone gets, publishing alone opens nothing to everyone.
#[laravel::test]
async fn with_reviewers_everyone_waits_for_an_approval(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let mut project = project_of(&it.author, ProjectAccess::Shared).await?;
    let mut before = draft_by(&it.author, PresentationKind::Map, &json!({ "title": "Before" })).await?;
    publish_in(&mut before, &project).await?;

    let form = format!("/presentations/{}/publish", it.made.id);
    let page = app.get(&form).acting_as(&it.author).await;
    page.assert_inertia().equals("reviewers", ());
    let group = group_of(&[&user().await?]).await?;
    let reviewers = Reviewers::try_from(group.name.clone()).expect("a name");
    feature::activate_with(settings::reviewers, reviewers).await?;
    let page = app.get(&form).acting_as(&it.author).await;
    page.assert_inertia().equals("reviewers", group.name.as_str());
    // It was published while nobody reviewed, and a project that opens now does not take it along.
    projects::change(&project, project.name.clone(), ProjectAccess::Public).await?;
    project = Project::find_or_fail(project.id).await?;
    assert_eq!(project.access, ProjectAccess::Public);
    publish(&app, &it.made, &it.author, project.id, 0)
        .await
        .assert_invalid(&["review"]);
    assert!(now(&it.made).await?.published.is_none());

    assert!(!now(&before).await?.for_everyone);
    let address = format!("/presentations/{}", before.id);
    app.get(&address).await.assert_not_found();
    app.get(&address).acting_as(&user().await?).await.assert_not_found();
    app.get(&address).acting_as(&it.author).await.assert_ok();

    Ok(())
}

/// Between the first check and the publishing, someone can be removed from the project, or the project deleted.
#[laravel::test]
async fn publishing_checks_the_project_again(app: Application) -> laravel::Result<()> {
    let _app = app;
    let it = case(PresentationKind::Map).await?;
    let visitor = Visitor::in_browser(Some(it.author.clone()));
    let project = project_of(&user().await?, ProjectAccess::Shared).await?;
    member(&project, &it.author, Role::Contributor, None).await?;
    ProjectMember::query().delete().await?;
    assert!(
        presentations::publish(&visitor, it.made.id, project.id, 0)
            .await
            .is_err()
    );
    // Or one that is deleted.
    let own = project_of(&it.author, ProjectAccess::Shared).await?;
    projects::delete(&own).await?;
    assert!(presentations::publish(&visitor, it.made.id, own.id, 0).await.is_err());
    assert!(now(&it.made).await?.published.is_none());

    Ok(())
}
