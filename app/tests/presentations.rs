//! Saving, publishing and taking down maps, stories and dashboards, and what becomes of them when something else goes.
mod support;

use app::models::{
    AgreedAccess, Dataset, DatasetDeletion, DatasetVersion, Presentation, PresentationKind, PresentationVersion,
    Project, ProjectAccess, ProjectMember, Role, User,
};
use app::policies::Visitor;
use app::services::large_files::LargeFiles;
use app::services::{accounts, deletions, presentations, projects};
use app::settings::{self, Reviewers};
use laravel::feature;
use laravel::model::{create, update};
use laravel::queue;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use support::presentations::{KINDS, content_with, draft_by, publish_in, vector_of};
use support::raster::{elevation, raster_version};
use support::{dataset_of, grant, group_of, member, project_of, user};

fn save(app: &Application, made: &Presentation, author: &User, revision: i32, content: &Value) -> TestRequest {
    app.put(format!("/presentations/{}/draft", made.id))
        .header("accept", "application/json")
        .json(json!({ "revision": revision, "content": content }))
        .acting_as(author)
}

fn publish(app: &Application, made: &Presentation, author: &User, project: Uuid, revision: i32) -> TestRequest {
    app.post(format!("/presentations/{}/publish", made.id))
        .json(json!({ "project": project, "revision": revision, "confirmed": true }))
        .acting_as(author)
}

/// Someone with a dataset of their own, a vector file in it, and an empty draft.
struct Case {
    author: User,
    dataset: Dataset,
    version: DatasetVersion,
    made: Presentation,
}

async fn case(kind: PresentationKind) -> laravel::Result<Case> {
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let version = vector_of(&dataset).await?;
    let made = draft_by(&author, kind, &json!({ "title": "Rain" })).await?;

    Ok(Case {
        author,
        dataset,
        version,
        made,
    })
}

async fn now(made: &Presentation) -> laravel::Result<Presentation> {
    Presentation::find_or_fail(made.id).await
}

/// Which versions the database says that it names, and whether in the draft and in what is published.
async fn noted(made: &Presentation) -> laravel::Result<Vec<(Uuid, bool, bool)>> {
    let rows = PresentationVersion::query()
        .filter(PresentationVersion::presentation_id.eq(made.id))
        .order_by(PresentationVersion::version_id.asc())
        .get()
        .await?;

    Ok(rows
        .iter()
        .map(|row| (row.version_id, row.in_draft, row.in_published))
        .collect())
}

fn ids(content: &Value) -> Vec<String> {
    let mut found = Vec::new();
    match content {
        Value::Object(fields) => {
            found.extend(fields.get("id").and_then(Value::as_str).map(str::to_owned));
            found.extend(fields.values().flat_map(ids));
        }
        Value::Array(values) => found.extend(values.iter().flat_map(ids)),
        _ => {}
    }

    found
}

#[laravel::test]
async fn a_new_one_is_a_draft_of_its_author(app: Application) -> laravel::Result<()> {
    let author = user().await?;
    app.post("/presentations")
        .form([("kind", "story"), ("title", "Rain")])
        .acting_as(&author)
        .await;
    let made = Presentation::query()
        .filter(Presentation::author_id.eq(author.id))
        .first_or_fail()
        .await?;
    assert_eq!(made.kind, PresentationKind::Story);
    assert_eq!(made.draft["title"], "Rain");
    assert!(made.published.is_none() && made.project_id.is_none() && !made.for_everyone);

    let list = app.get("/presentations").acting_as(&author).await.assert_inertia();
    list.equals("presentations.data.0.title", "Rain");
    for (kind, title) in [("poster", "Rain"), ("map", "")] {
        app.post("/presentations")
            .json(json!({ "kind": kind, "title": title }))
            .acting_as(&author)
            .await
            .assert_unprocessable();
    }

    Ok(())
}

/// An id such as “a” or “b” would tell a reader that something before it was left out.
#[laravel::test]
async fn new_parts_get_random_ids_and_are_still_named_right(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let version = it.version.id;
    let content = json!({
        "title": "Rain",
        "layers": [{ "id": "a", "version_id": version }, { "id": "b", "version_id": version, "title": "Upper" }],
        "sections": [{ "id": "c", "text": "Look.", "shown": ["b"], "steps": { "b": 0 },
            "chart": { "id": "d", "version_id": version, "question": {} } }],
    });
    let answer = save(&app, &it.made, &it.author, 0, &content).await;
    let answer = answer.assert_ok().json();
    let stored = &answer["content"];
    assert_eq!(answer["revision"], 1);
    assert_eq!(now(&it.made).await?.draft, *stored, "the answer is what is stored");

    let first = ids(stored);
    assert_eq!(first.len(), 4);
    assert!(first.iter().all(|id| id.len() == 16), "{first:?}");
    let upper = &stored["layers"][1];
    assert_eq!(upper["title"], "Upper");
    assert_eq!(stored["sections"][0]["shown"], json!([upper["id"]]));
    assert_eq!(
        stored["sections"][0]["steps"],
        json!({ upper["id"].as_str().expect("an id"): 0 })
    );

    // Those that are stored keep their ids, and a new one between them gets its own.
    let mut changed = stored.clone();
    let layers = changed["layers"].as_array_mut().expect("a list");
    layers.insert(1, json!({ "id": "a", "version_id": version }));
    let answer = save(&app, &it.made, &it.author, 1, &changed).await.assert_ok().json();
    let second = ids(&answer["content"]);
    assert_eq!(second.len(), 5);
    assert!(first.iter().all(|id| second.contains(id)));
    assert!(!second.contains(&"a".to_owned()));

    Ok(())
}

#[laravel::test]
async fn an_old_revision_changes_nothing(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    save(&app, &it.made, &it.author, 0, &json!({ "title": "One" }))
        .await
        .assert_ok();
    let late = save(&app, &it.made, &it.author, 0, &json!({ "title": "Two" })).await;
    assert_eq!(late.status(), 409);
    let stored = now(&it.made).await?;
    assert_eq!((stored.revision, &stored.draft["title"]), (1, &json!("One")));

    Ok(())
}

/// Names of columns and values match only with their spaces, which Laravel would trim.
#[laravel::test]
async fn spaces_in_names_of_columns_stay(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let content = json!({
        "title": "Rain",
        "layers": [{ "id": "a", "version_id": it.version.id, "style": { "type": "vector", "layers": [{
            "layer": "places", "colour": "#112233", "mode": "steps", "by": "people ",
            "stops": [{ "value": 5.0, "colour": "#445566", "label": null }], "label": "people ", "popup": ["people "],
        }] } }],
        "tiles": [{ "id": "b", "type": "bars", "chart": { "id": "c", "version_id": it.version.id, "question": {
            "group_by": ["people "], "filters": [{ "column": "country", "is": "equal", "value": " Austria " }],
        } } }],
    });
    let answer = save(&app, &it.made, &it.author, 0, &content).await.assert_ok().json();
    let stored = &answer["content"];
    assert_eq!(stored["layers"][0]["style"], content["layers"][0]["style"]);
    let question = &stored["tiles"][0]["chart"]["question"];
    assert_eq!(question["group_by"], json!(["people "]));
    assert_eq!(question["filters"][0]["value"], " Austria ");

    // What is stored can be sent again as it is.
    save(&app, &it.made, &it.author, 1, stored).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_wrong_content_is_refused_at_its_place(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let version = it.version.id;
    let layer = |more: Value| {
        let mut layer = json!({ "id": "a", "version_id": version });
        layer
            .as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        json!({ "title": "Rain", "layers": [layer] })
    };
    let eleven: Vec<_> = (0..11)
        .map(|id| json!({ "id": id.to_string(), "version_id": version }))
        .collect();
    let styled = |style: Value| layer(json!({ "style": style }));
    let vector = |more: Value| {
        let mut one = json!({ "layer": "places", "colour": null, "mode": "single", "by": null, "stops": [],
            "label": null, "popup": [] });
        one.as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        styled(json!({ "type": "vector", "layers": [one] }))
    };

    for (content, place) in [
        (json!({ "title": "Rain", "colour": "red" }), "content"),
        (layer(json!({ "colour": "red" })), "content.layers.0"),
        (json!({}), "content"),
        (json!({ "title": " " }), "content.title"),
        (json!({ "title": "x".repeat(256) }), "content.title"),
        (json!({ "title": "a\u{0}b" }), "content.title"),
        (
            json!({ "title": "Rain", "summary": "x".repeat(10_001) }),
            "content.summary",
        ),
        (json!({ "title": "Rain", "view": [10, 50, 5, 40] }), "content.view"),
        (json!({ "title": "Rain", "layers": eleven }), "content.layers"),
        (
            json!({ "title": "Rain", "layers": [
                { "id": "a", "version_id": version }, { "id": "a", "version_id": version },
            ] }),
            "content.title",
        ),
        (
            json!({ "title": "Rain", "sections": [{ "id": "a" }] }),
            "content.sections",
        ),
        (
            json!({ "title": "Rain", "tiles": [{ "id": "a", "type": "text" }] }),
            "content.tiles",
        ),
        (layer(json!({ "opacity": 1.5 })), "content.layers.0.opacity"),
        (layer(json!({ "step": 1 })), "content.layers.0.step"),
        (layer(json!({ "off": ["roads"] })), "content.layers.0.off"),
        (
            styled(json!({ "type": "ramp", "min": 0, "max": 1, "ramp": "viridis" })),
            "content.layers.0.style",
        ),
        (
            styled(json!({ "type": "vector", "layers": [], "extra": 1 })),
            "content.layers.0.style",
        ),
        (vector(json!({ "label": "missing" })), "content.layers.0.style"),
        (
            vector(json!({ "mode": "categories", "by": "country",
                "stops": [{ "value": "x".repeat(256), "colour": "#112233", "label": null }] })),
            "content.layers.0.style",
        ),
        (vector(json!({ "colour": "url(x)" })), "content.layers.0.style"),
    ] {
        let answer = save(&app, &it.made, &it.author, 0, &content).await;
        assert_eq!(answer.status(), 422, "{content}");
        let errors = answer.json()["errors"].clone();
        let places: Vec<_> = errors.as_object().expect("the errors").keys().collect();
        assert!(
            places.iter().any(|found| found.starts_with(place)),
            "{content}: {places:?}"
        );
    }
    let stored = now(&it.made).await?;
    assert_eq!((stored.revision, stored.draft), (0, json!({ "title": "Rain" })));

    // What a layer of one colour does not use is not kept.
    let unused = vector(json!({ "by": "missing", "stops": [{ "value": 1, "colour": "#112233", "label": null }] }));
    let answer = save(&app, &it.made, &it.author, 0, &unused).await.assert_ok().json();
    let style = &answer["content"]["layers"][0]["style"]["layers"][0];
    assert_eq!((&style["by"], &style["stops"]), (&json!(null), &json!([])));

    let broken = app
        .put(format!("/presentations/{}/draft", it.made.id))
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body("{\"revision\": 0, ")
        .acting_as(&it.author)
        .await;
    assert_eq!(broken.status(), 400);

    Ok(())
}

#[laravel::test]
async fn sections_and_tiles_are_checked(app: Application) -> laravel::Result<()> {
    let story = case(PresentationKind::Story).await?;
    let board = case(PresentationKind::Dashboard).await?;
    let (_dir, file) = elevation();
    let raster = raster_version(&app, &dataset_of(&board.author).await?, &file).await?;
    let chart = |version: Uuid, question: Value| json!({ "id": "c", "version_id": version, "question": question });
    let tile = |more: Value| {
        let mut tile = json!({ "id": "a", "type": "bars" });
        tile.as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        json!({ "title": "Rain", "tiles": [tile] })
    };
    let section = |more: Value| json!({ "title": "Rain", "sections": [more] });

    for (it, content) in [
        (&story, section(json!({ "id": "a", "shown": ["missing"] }))),
        (&story, section(json!({ "id": "a", "steps": { "missing": 1 } }))),
        (
            &story,
            json!({ "title": "Rain", "layers": [{ "id": "b", "version_id": story.version.id }],
                "sections": [{ "id": "a", "steps": { "b": 1 } }] }),
        ),
        (&story, section(json!({ "id": "a", "photo": { "image_id": "x" } }))),
        (&board, tile(json!({}))),
        (
            &board,
            tile(json!({ "type": "text", "chart": chart(board.version.id, json!({})) })),
        ),
        (&board, tile(json!({ "type": "map", "text": "No" }))),
        (
            &board,
            tile(json!({ "chart": chart(board.version.id, json!({ "layer": 2 })) })),
        ),
        (
            &board,
            tile(json!({ "chart": chart(board.version.id, json!({ "colums": [] })) })),
        ),
        (&board, tile(json!({ "chart": chart(raster.id, json!({})) }))),
        (
            &board,
            json!({ "title": "Rain", "tiles": [{ "id": "a", "type": "map" }, { "id": "b", "type": "map" }] }),
        ),
    ] {
        let answer = save(&app, &it.made, &it.author, 0, &content).await;
        assert_eq!(answer.status(), 422, "{content}");
    }

    Ok(())
}

/// Which colours a raster takes is only in its file.
#[laravel::test]
async fn a_style_is_checked_against_the_raster_too(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&it.author).await?, &file).await?;
    let styled = |min: f64| {
        json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id,
            "style": { "type": "ramp", "min": min, "max": 900.0, "ramp": "magma" } }] })
    };
    save(&app, &it.made, &it.author, 0, &styled(1000.0))
        .await
        .assert_unprocessable();
    save(&app, &it.made, &it.author, 0, &styled(100.0)).await.assert_ok();

    Ok(())
}

/// The answer does not tell whether a version exists that the author may not open.
#[laravel::test]
async fn a_hidden_version_is_refused_like_a_missing_one(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let hidden = vector_of(&dataset_of(&user().await?).await?).await?;
    let style = json!({ "type": "vector", "layers": [{ "layer": "no such", "colour": null, "mode": "single",
        "by": null, "stops": [], "label": null, "popup": [] }] });
    let mut answers = Vec::new();
    for version in [hidden.id, laravel::str::uuid7()] {
        let content = json!({
            "title": "Rain",
            "layers": [{ "id": "a", "version_id": version, "style": style, "off": ["no such"], "step": 7 }],
            "tiles": [{ "id": "b", "type": "bars",
                "chart": { "id": "c", "version_id": version, "question": { "layer": 9 } } }],
        });
        let answer = save(&app, &it.made, &it.author, 0, &content).await;
        answers.push(answer.assert_unprocessable().text());
    }
    assert_eq!(answers[0], answers[1]);

    Ok(())
}

/// Losing access to a dataset does not stop the author from saving, but gives them nothing new of it.
#[laravel::test]
async fn an_author_goes_on_without_access_to_a_dataset(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let lent = dataset_of(&user().await?).await?;
    let version = vector_of(&lent).await?;
    let access = grant(&lent, &it.author, None).await?;
    let content = json!({
        "title": "Rain",
        "layers": [{ "id": "a", "version_id": version.id }],
        "tiles": [{ "id": "b", "type": "bars", "chart": { "id": "c", "version_id": version.id, "question": {} } }],
    });
    let answer = save(&app, &it.made, &it.author, 0, &content).await.assert_ok().json();
    access.delete().await?;

    let mut content = answer["content"].clone();
    content["title"] = json!("Snow");
    content["layers"][0]["opacity"] = json!(0.5);
    let answer = save(&app, &it.made, &it.author, 1, &content).await.assert_ok().json();

    let stored = &answer["content"];
    let mut asks_more = stored.clone();
    asks_more["tiles"][0]["chart"]["question"] = json!({ "layer": 1 });
    let mut looks_new = stored.clone();
    looks_new["layers"][0]["off"] = json!(["places"]);
    let mut again = stored.clone();
    again["layers"]
        .as_array_mut()
        .expect("a list")
        .push(json!({ "id": "x", "version_id": version.id }));
    for content in [asks_more, looks_new, again] {
        save(&app, &it.made, &it.author, 2, &content)
            .await
            .assert_unprocessable();
    }

    // The editor learns which dataset is gone by finding nothing about it.
    let page = app
        .get(format!("/presentations/{}/edit", it.made.id))
        .acting_as(&it.author)
        .await;
    page.assert_inertia().equals("sources", json!([]));
    assert!(!page.text().contains(&lent.id.to_string()));

    Ok(())
}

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
    let _app = app;
    let it = case(PresentationKind::Map).await?;
    let project = project_of(&user().await?, ProjectAccess::Public).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": it.version.id }] });
    let mut made = draft_by(&it.author, PresentationKind::Map, &content).await?;
    publish_in(&mut made, &project).await?;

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
    let _app = app;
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

    let group = group_of(&[&user().await?]).await?;
    let reviewers = Reviewers::try_from(group.name).expect("a name");
    feature::activate_with(settings::reviewers, reviewers).await?;
    // It was published while nobody reviewed, and a project that opens now does not take it along.
    projects::change(&project, project.name.clone(), ProjectAccess::Public).await?;
    project = Project::find_or_fail(project.id).await?;
    assert_eq!(project.access, ProjectAccess::Public);
    publish(&app, &it.made, &it.author, project.id, 0)
        .await
        .assert_valid(&[]);

    for made in [&before, &it.made] {
        assert!(!now(made).await?.for_everyone);
        let address = format!("/presentations/{}", made.id);
        app.get(&address).await.assert_not_found();
        app.get(&address).acting_as(&user().await?).await.assert_not_found();
        app.get(&address).acting_as(&it.author).await.assert_ok();
    }

    Ok(())
}

#[laravel::test]
async fn turning_assistants_off_also_stops_the_last_one(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let mut made = now(&it.made).await?;
    update!(made {
        drafted_through: Some(7_i64)
    })
    .await?;
    for open in [true, false] {
        app.put(format!("/presentations/{}/assistants", made.id))
            .json(json!({ "open": open }))
            .acting_as(&it.author)
            .await;
        let stored = now(&made).await?;
        assert_eq!(
            (stored.open_to_assistants, stored.drafted_through.is_some()),
            (open, open)
        );
    }

    // A change in the browser is the author's own, which the assistant has not seen.
    update!(made {
        drafted_through: Some(8_i64)
    })
    .await?;
    save(&app, &made, &it.author, 0, &json!({ "title": "Mine" }))
        .await
        .assert_ok();
    assert_eq!(now(&made).await?.drafted_through, None);

    Ok(())
}

/// Two requests that both passed the first check: the second finds the draft changed once it holds it.
#[laravel::test]
async fn of_two_changes_at_once_one_is_kept(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let visitor = Visitor::in_browser(Some(it.author.clone()));
    let loaded = now(&it.made).await?;
    let (tiles, files) = (app.resolve().await, app.resolve().await);
    let change = |title: &str| {
        let body = json!({ "revision": 0, "content": { "title": title } }).to_string();
        app::services::presentation_checks::read(body.as_bytes())
    };
    presentations::save(&visitor, &loaded, change("One")?, &tiles, &files).await?;
    let second = presentations::save(&visitor, &loaded, change("Two")?, &tiles, &files).await;
    assert!(second.is_err());
    assert_eq!(now(&it.made).await?.draft["title"], "One");

    // The same for a project that someone is removed from, between the page and the publishing.
    let project = project_of(&user().await?, ProjectAccess::Shared).await?;
    member(&project, &it.author, Role::Contributor, None).await?;
    ProjectMember::query().delete().await?;
    assert!(
        presentations::publish(&visitor, it.made.id, project.id, 1)
            .await
            .is_err()
    );
    // Or one that is deleted.
    let own = project_of(&it.author, ProjectAccess::Shared).await?;
    projects::delete(&own).await?;
    assert!(presentations::publish(&visitor, it.made.id, own.id, 1).await.is_err());
    assert!(now(&it.made).await?.published.is_none());

    Ok(())
}
