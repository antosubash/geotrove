//! The page of a project, and the other pages that show what is published in it.
mod support;

use app::models::{AgreedAccess, DatasetVersion, Presentation, PresentationKind, Project, ProjectAccess, Role, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use support::presentation_reviewing::{Case, open_to_everyone};
use support::presentations::{draft_by, publish_in, vector_of};
use support::{dataset_of, member, project_of, tag, user, version_of};

async fn published(author: &User, project: &Project, content: serde_json::Value) -> laravel::Result<Presentation> {
    let mut made = draft_by(author, PresentationKind::Story, &content).await?;
    publish_in(&mut made, project).await?;

    Ok(made)
}

#[laravel::test]
async fn the_page_lists_what_the_reader_may_see_and_counts_only_that(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let open = published(
        &owner,
        &project,
        json!({ "title": "Open story", "summary": "About snow." }),
    )
    .await?;
    let mut held = published(&owner, &project, json!({ "title": "Held story" })).await?;
    update!(held { for_everyone: false }).await?;
    draft_by(&owner, PresentationKind::Map, &json!({ "title": "Only a draft" })).await?;
    let url = format!("/projects/{}", project.id);

    let page = app.get(&url).await;
    page.assert_inertia()
        .equals("presentations.total", 1)
        .equals("presentations.data.0.id", open.id.to_string())
        .equals("presentations.data.0.title", "Open story")
        .equals("presentations.data.0.summary", "About snow.")
        .equals("presentations.data.0.kind", "story")
        .equals("leading", None::<String>);
    assert!(!page.text().contains("Held story") && !page.text().contains("Only a draft"));
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("presentations.total", 2);

    Ok(())
}

#[laravel::test]
async fn what_is_published_has_the_picture_of_a_layer_that_the_reader_gets(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let (open, private) = (dataset_of(&owner).await?, dataset_of(&owner).await?);
    let (below, above) = (vector_of(&open).await?, vector_of(&private).await?);
    open_to_everyone(&open).await?;
    let layers = json!([
        { "id": "a", "version_id": below.id },
        { "id": "b", "version_id": above.id },
        { "id": "c", "version_id": below.id, "shown": false },
    ]);
    let sections = json!([
        { "id": "1", "text": "No map here." },
        { "id": "2", "text": "Both.", "shown": ["a", "b"] },
        { "id": "3", "text": "Later.", "shown": ["c"] },
    ]);
    let mut content = json!({ "title": "Two layers", "layers": layers, "sections": sections });
    let mut story = published(&owner, &project, content.clone()).await?;
    let picture = |version: &DatasetVersion| format!("/versions/{}/picture", version.id);
    let url = format!("/projects/{}", project.id);

    // The top one of those that the first section with a map shows.
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("presentations.data.0.picture", picture(&above));
    let guest = app.get(&url).await;
    guest
        .assert_inertia()
        .equals("presentations.data.0.picture", picture(&below));
    assert!(!guest.text().contains(&above.id.to_string()));

    // A map has the top one of those that are on it.
    content["sections"] = json!([]);
    update!(story {
        kind: PresentationKind::Map,
        published: content,
    })
    .await?;
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("presentations.data.0.picture", picture(&above));

    Ok(())
}

#[laravel::test]
async fn its_datasets_have_pictures_unless_they_are_withdrawn(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset {
        project_id: Some(project.id),
        agreed_access: Some(AgreedAccess::Public),
    })
    .await?;
    let mut version = version_of(&dataset).await?;
    let url = format!("/projects/{}", project.id);

    app.get(&url)
        .await
        .assert_inertia()
        .equals("datasets.data.0.kind", "raster")
        .equals("datasets.data.0.picture", format!("/versions/{}/picture", version.id));

    update!(version {
        withdrawn_at: Some(laravel::now())
    })
    .await?;
    app.get(&url)
        .await
        .assert_inertia()
        .equals("datasets.data.0.title", dataset.title.as_str())
        .equals("datasets.data.0.kind", None::<()>)
        .equals("datasets.data.0.picture", None::<()>);

    Ok(())
}

#[laravel::test]
async fn the_owner_chooses_one_that_leads_while_it_is_published_there(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let other = project_of(&owner, ProjectAccess::Public).await?;
    let mut first = published(&owner, &project, json!({ "title": "First" })).await?;
    published(&owner, &project, json!({ "title": "Second" })).await?;
    let elsewhere = published(&owner, &other, json!({ "title": "Elsewhere" })).await?;
    let url = format!("/projects/{}", project.id);
    let choose = |id: String| app.patch(&url).acting_as(&owner).form(&[("leading", id)]);

    choose(elsewhere.id.to_string()).await.assert_invalid(&["leading"]);
    choose(first.id.to_string()).await.assert_valid(&[]);
    app.get(&url)
        .await
        .assert_inertia()
        .equals("leading.id", first.id.to_string())
        // Not a second time among the others.
        .equals("presentations.total", 1);

    publish_in(&mut first, &other).await?;
    app.get(&url)
        .await
        .assert_inertia()
        .equals("leading", None::<String>)
        .equals("presentations.total", 1);

    publish_in(&mut first, &project).await?;
    choose(String::new()).await.assert_valid(&[]);
    app.get(&url)
        .await
        .assert_inertia()
        .equals("leading", None::<String>)
        .equals("presentations.total", 2);

    Ok(())
}

#[laravel::test]
async fn the_leading_one_is_not_named_to_who_may_not_see_it(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let mut made = published(&owner, &project, json!({ "title": "Held story" })).await?;
    let url = format!("/projects/{}", project.id);
    app.patch(&url)
        .acting_as(&owner)
        .form(&[("leading", made.id.to_string())])
        .await
        .assert_valid(&[]);
    update!(made { for_everyone: false }).await?;

    let page = app.get(&url).await;
    page.assert_inertia()
        .equals("leading", None::<String>)
        .equals("presentations.total", 0);
    assert!(!page.text().contains("Held story") && !page.text().contains(&made.id.to_string()));

    Ok(())
}

#[laravel::test]
async fn the_owner_writes_what_the_project_is_about(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    let url = format!("/projects/{}", project.id);
    let write = |text: String| app.patch(&url).acting_as(&owner).form(&[("about", text)]);

    write("x".repeat(10_001)).await.assert_invalid(&["about"]);
    write("## Snow\n\nWe **measure** it.".into()).await.assert_valid(&[]);
    app.get(&url)
        .await
        .assert_inertia()
        .equals("project.about", "## Snow\n\nWe **measure** it.");

    // A form that sends only the name leaves the text alone.
    app.patch(&url)
        .acting_as(&owner)
        .form([("name", "Winter")])
        .await
        .assert_valid(&[]);
    app.get(&url)
        .await
        .assert_inertia()
        .equals("project.about", "## Snow\n\nWe **measure** it.");

    write(String::new()).await.assert_valid(&[]);
    app.get(&url).await.assert_inertia().equals("project.about", "");

    Ok(())
}

#[laravel::test]
async fn a_shared_link_names_only_what_guests_may_open(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut project = project_of(&owner, ProjectAccess::Public).await?;
    let made = published(
        &owner,
        &project,
        json!({ "title": "Snow story", "summary": "Forty winters." }),
    )
    .await?;
    update!(project {
        about: "## Snow\n\n1. We **measure** `it`, *yearly*, [since 1980](https://example.org/x).".to_owned()
    })
    .await?;
    let pages = [
        format!("/projects/{}", project.id),
        format!("/presentations/{}", made.id),
    ];
    let default = tag(&app.get("/login").await, "og:description");

    let page = app.get(&pages[0]).await;
    assert!(tag(&page, "og:title").starts_with("Alpine water"));
    assert_eq!(tag(&page, "og:description"), "Snow We measure it, yearly, since 1980.");
    let page = app.get(&pages[1]).await;
    assert!(tag(&page, "og:title").starts_with("Snow story"));
    assert_eq!(tag(&page, "og:description"), "Forty winters.");

    update!(project {
        access: ProjectAccess::Internal
    })
    .await?;
    for url in &pages {
        // The owner can still open it. A page that they save or forward tells nothing.
        let page = app.get(url).acting_as(&owner).await;
        page.assert_ok();
        assert_eq!(tag(&page, "og:title"), laravel::config().app.name);
        assert_eq!(tag(&page, "og:description"), default);
    }

    Ok(())
}

#[laravel::test]
async fn the_start_page_shows_the_three_newest_that_everyone_may_see(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let open = project_of(&owner, ProjectAccess::Public).await?;
    let closed = project_of(&owner, ProjectAccess::Shared).await?;
    for title in ["Oldest", "Older", "Newer", "Newest"] {
        published(&owner, &open, json!({ "title": title })).await?;
        app.travel(1.days());
    }
    published(&owner, &closed, json!({ "title": "For members" })).await?;

    // The same for someone who is signed in.
    for page in [app.get("/").await, app.get("/").acting_as(&owner).await] {
        page.assert_inertia()
            .has_count("presentations", 3)
            .equals("presentations.0.title", "Newest")
            .equals("presentations.2.title", "Older");
        assert!(!page.text().contains("For members"));
    }

    Ok(())
}

#[laravel::test]
async fn a_dataset_page_lists_those_that_show_it(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let author = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut version = vector_of(&dataset).await?;
    let project = project_of(&author, ProjectAccess::Shared).await?;
    let content = json!({ "title": "Rain map", "layers": [{ "id": "a", "version_id": version.id }] });
    published(&author, &project, content).await?;
    let noted = published(&author, &project, json!({ "title": "Other data" })).await?;
    let url = format!("/datasets/{}", dataset.id);
    let shown = async || app.get(&url).acting_as(&owner).await;

    // The owner of the data may not see what is published in a project that they are not in.
    shown().await.assert_inertia().has_count("presentations", 0);
    member(&project, &owner, Role::Viewer, None).await?;
    shown()
        .await
        .assert_inertia()
        .has_count("presentations", 1)
        .equals("presentations.0.title", "Rain map");
    assert!(!shown().await.text().contains(&noted.id.to_string()));

    // Its readers get no layer of a withdrawn version, so the page does not say that it shows the data.
    update!(version {
        withdrawn_at: laravel::now()
    })
    .await?;
    shown().await.assert_inertia().has_count("presentations", 0);

    Ok(())
}

#[laravel::test]
async fn the_author_sees_there_what_waits_for_a_review(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    let owner = user().await?;
    let mut project = Project::find_or_fail(case.project.id).await?;
    update!(project { owner_id: owner.id }).await?;
    member(&project, &case.author, Role::Contributor, None).await?;
    let url = format!("/projects/{}", project.id);
    let of = async |person: &User| case.app.get(&url).acting_as(person).await;

    of(&case.author).await.assert_inertia().has_count("waiting", 0);
    let review = case.send().await?;

    of(&case.author)
        .await
        .assert_inertia()
        .has_count("waiting", 1)
        .equals("waiting.0.id", case.made.id.to_string())
        .equals("waiting.0.title", "Rain")
        .equals("presentations.total", 0);
    // Nobody else learns that something is coming.
    for page in [of(&owner).await, case.app.get(&url).await] {
        page.assert_inertia().has_count("waiting", 0);
        assert!(!page.text().contains("Rain"));
    }

    case.approve(&review).await.assert_valid(&[]);
    of(&case.author)
        .await
        .assert_inertia()
        .has_count("waiting", 0)
        .equals("presentations.total", 1);

    Ok(())
}

#[laravel::test]
async fn a_title_comes_only_from_what_the_reader_gets(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    case.publish_approved().await?;
    let guest = case.app.get(format!("/projects/{}", case.project.id)).await;
    guest.assert_inertia().equals("presentations.data.0.title", "Rain");
    case.app
        .get("/")
        .await
        .assert_inertia()
        .equals("presentations.0.title", "Rain");

    Ok(())
}

#[laravel::test]
async fn a_dataset_that_opens_after_the_review_names_nothing_to_guests(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    let dataset = dataset_of(&case.author).await?;
    let version = vector_of(&dataset).await?;
    case.save(&json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id }] }))
        .await?;
    case.publish_approved().await?;
    open_to_everyone(&dataset).await?;
    let url = format!("/datasets/{}", dataset.id);

    let guest = case.app.get(&url).await;
    guest.assert_inertia().has_count("presentations", 0);
    assert!(!guest.text().contains(&case.made.id.to_string()));
    case.app
        .get(&url)
        .acting_as(&case.author)
        .await
        .assert_inertia()
        .has_count("presentations", 1);

    Ok(())
}

#[laravel::test]
async fn the_lists_of_a_person_have_pictures_of_what_they_can_open(app: Application) -> laravel::Result<()> {
    let (owner, reader) = (user().await?, user().await?);
    let project = project_of(&owner, ProjectAccess::Shared).await?;
    member(&project, &reader, Role::Viewer, None).await?;
    let picture = |version: &DatasetVersion| format!("/versions/{}/picture", version.id);

    let mut shared = dataset_of(&owner).await?;
    update!(shared {
        project_id: Some(project.id),
        agreed_access: Some(AgreedAccess::Shared),
    })
    .await?;
    let older = version_of(&shared).await?;
    app.travel(1.minutes());
    let mut private = dataset_of(&owner).await?;
    update!(private {
        project_id: Some(project.id)
    })
    .await?;
    let newest = version_of(&private).await?;
    app.travel(1.minutes());
    // One without a file has no picture, so it does not count.
    let mut empty = dataset_of(&owner).await?;
    update!(empty {
        project_id: Some(project.id)
    })
    .await?;

    // Each project has its own newest one.
    let mut second = project_of(&owner, ProjectAccess::Shared).await?;
    update!(second { name: "ZZ, the last" }).await?;
    let mut hidden = dataset_of(&owner).await?;
    update!(hidden {
        project_id: Some(second.id)
    })
    .await?;
    let alone = version_of(&hidden).await?;
    member(&second, &reader, Role::Viewer, None).await?;

    let list = app.get("/projects").acting_as(&owner).await.assert_inertia();
    list.equals("projects.0.picture", picture(&newest));
    list.equals("projects.1.picture", picture(&alone));
    let list = app.get("/projects").acting_as(&reader).await;
    list.assert_inertia().equals("projects.0.picture", picture(&older));
    list.assert_inertia().equals("projects.1.picture", None::<()>);
    assert!(!list.text().contains(&newest.id.to_string()) && !list.text().contains(&alone.id.to_string()));

    let layers = json!([{ "id": "a", "version_id": older.id }]);
    draft_by(
        &owner,
        PresentationKind::Map,
        &json!({ "title": "A draft", "layers": layers }),
    )
    .await?;
    app.get("/presentations")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("presentations.data.0.picture", picture(&older));

    Ok(())
}
