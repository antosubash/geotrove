//! Datasets that everyone may find, but not open.

mod support;

use app::models::{
    AccessLog, AgreedAccess, Attachment, Dataset, DatasetVersion, Kind, ProjectAccess, Role, Status, User,
};
use app::services::projects;
use app::services::tokens::{self, Holder};
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::date;
use serde_json::Value;
use support::levels::{offer_to_find, open, open_from};
use support::mcp::call;
use support::photos::{PLACE, archive_of, cover, photo};
use support::vector::{cities, vector_version};
use support::{People, administrator, in_days, member, outlined_version, people, user, ways_to_ask};

/// Of the project.
const INVISIBLE_NAME: &str = "Orchid watch";

/// The people, with a dataset that has a released file of cities and more that a finder must not learn.
async fn ready(app: &Application) -> laravel::Result<(People, DatasetVersion)> {
    let mut people = people().await?;
    let (_dir, file) = cities();
    let mut version = vector_version(app, &people.dataset, &file).await?;
    update!(version {
        original_name: "secret-name.gpkg",
        change_note: Some("Secret note".to_owned()),
        checksum: Some("c0ffee".repeat(10)),
        size_bytes: 2_000_000,
        released_at: in_days(-3),
    })
    .await?;
    create!(Attachment {
        version_id: version.id,
        name: "secret-attachment.txt",
        size_bytes: 1,
        checksum: "",
        key: "none",
    })
    .await?;
    let mut dataset = people.dataset.clone();
    update!(dataset {
        keywords: "Orchids\nAlps",
        authors: "Lovelace, Ada",
        covers_from: Some(date(2001, 1, 1)),
        covers_to: Some(date(2003, 1, 1)),
        source_url: Some("https://example.org/orchids".to_owned()),
    })
    .await?;
    let mut project = people.project.clone();
    update!(project { name: INVISIBLE_NAME }).await?;
    member(&people.project, &people.owner, Role::Contributor, None).await?;
    people.dataset = dataset;

    Ok((people, version))
}

fn url_of(people: &People) -> String {
    format!("/datasets/{}", people.dataset.id)
}

fn set(app: &Application, people: &People, wish: Value) -> TestRequest {
    app.patch(format!("{}/project", url_of(people)))
        .json(wish)
        .acting_as(&people.owner)
}

async fn is_offered(people: &People) -> laravel::Result<bool> {
    Ok(Dataset::find_or_fail(people.dataset.id).await?.on_request)
}

fn props(page: &TestResponse, component: &str) -> Value {
    Value::Object(page.assert_inertia().component(component).page().props.clone())
}

fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<_> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

#[laravel::test]
async fn a_finder_reads_the_details_and_nothing_of_the_files(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    // The project itself is public, but the page does not say that the dataset is in it.
    open(&people, Some(AgreedAccess::Internal), Some(ProjectAccess::Public)).await?;
    offer_to_find(&people.dataset).await?;
    app.command("settings:set help_contact 'Room 12'")
        .await
        .assert_successful();

    let secrets = [
        version.id.to_string(),
        "secret".to_owned(),
        "Secret".to_owned(),
        "c0ffee".to_owned(),
        INVISIBLE_NAME.to_owned(),
        people.project.id.to_string(),
        people.colleague.name.clone(),
        people.owner.email.clone(),
        // A column, and the outline.
        "population".to_owned(),
        "footprint".to_owned(),
        "bounds".to_owned(),
    ];
    let stranger = people.named("stranger");
    for headers in ways_to_ask(&app).await {
        for person in [None, Some(stranger)] {
            for url in [url_of(&people), format!("{}/versions/1", url_of(&people))] {
                let mut request = app.get(&url);
                for (name, value) in &headers {
                    request = request.header(name, value);
                }
                if let Some(person) = person {
                    request = request.acting_as(person);
                }
                let page = request.await;
                page.assert_ok();
                let text = page.text();
                assert!(text.contains("Snow depth"), "{url}");
                for secret in &secrets {
                    assert!(!text.contains(secret.as_str()), "{url} {headers:?} shows {secret}");
                }
            }
        }
    }

    let page = app.get(url_of(&people)).await;
    let shown = props(&page, "datasets/found");
    assert_eq!(shown["kind"], "vector");
    assert_eq!(shown["contact"], "Room 12");
    assert_eq!(shown["dataset"]["owner"], people.owner.name);
    assert_eq!(shown["dataset"]["description"], "Measured every winter.");
    assert_eq!(shown["dataset"]["keywords"], json!(["Orchids", "Alps"]));
    assert_eq!(shown["dataset"]["source_url"], "https://example.org/orchids");
    let newest = &shown["versions"]["shown"];
    assert_eq!(
        keys(newest),
        ["address", "number", "released_at", "size", "withdrawn_at"]
    );
    assert_eq!(newest["number"], 1);
    assert_eq!(newest["size"], "2 MB");
    assert_eq!(shown["versions"]["all"].as_array().map(Vec::len), Some(1));
    // Nobody has opened anything.
    assert_eq!(AccessLog::query().count().await?, 0);

    // A chat that shows the link shows the same as the page.
    assert!(
        page.text().contains("og:title\" content=\"Snow depth"),
        "{}",
        page.text()
    );
    assert!(page.text().contains("Measured every winter."));

    Ok(())
}

#[laravel::test]
async fn a_finder_gets_only_the_pages_of_released_versions(app: Application) -> laravel::Result<()> {
    let (people, mut first) = ready(&app).await?;
    let mut second = support::version_of(&people.dataset).await?;
    update!(second { released_at: None }).await?;
    offer_to_find(&people.dataset).await?;
    let url = url_of(&people);

    let shown = props(&app.get(&url).await, "datasets/found");
    assert_eq!(shown["versions"]["shown"]["number"], 1);
    assert_eq!(shown["versions"]["all"].as_array().map(Vec::len), Some(1));
    for number in ["2", "3", "0"] {
        app.get(format!("{url}/versions/{number}")).await.assert_not_found();
    }

    update!(second {
        released_at: laravel::now()
    })
    .await?;
    update!(first {
        withdrawn_at: laravel::now(),
        withdrawn_reason: Some("Secret reason".to_owned()),
    })
    .await?;
    let page = app.get(format!("{url}/versions/1")).await;
    assert!(!page.text().contains("Secret reason"));
    let shown = props(&page, "datasets/found");
    assert_eq!(shown["versions"]["shown"]["number"], 1);
    assert!(shown["versions"]["shown"]["withdrawn_at"].is_string());
    assert_eq!(shown["versions"]["shown"]["size"], Value::Null);
    assert_eq!(shown["versions"]["all"].as_array().map(Vec::len), Some(2));
    assert_eq!(shown["kind"], "raster", "of the newest version");

    // Of what is withdrawn, not even the kind.
    update!(second {
        withdrawn_at: laravel::now()
    })
    .await?;
    let shown = props(&app.get(&url).await, "datasets/found");
    assert_eq!(shown["kind"], Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_collection_says_no_more_than_that_it_holds_photos(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = archive_of(&people.dataset).await?;
    let image = cover(photo(&version, "walk.jpg", Some(PLACE)).await?, &json!([])).await?;

    let wish = json!({ "agreed_access": null, "on_request": true, "project": null });
    set(&app, &people, wish.clone()).await.assert_invalid(&["on_request"]);
    support::photos::check(&image).await?;
    set(&app, &people, wish).await.assert_valid(&[]);

    let page = app.get(url_of(&people)).await;
    let text = page.text();
    for secret in [
        image.id.to_string(),
        version.id.to_string(),
        "walk.jpg".to_owned(),
        "snow.tif".to_owned(),
    ] {
        assert!(!text.contains(&secret), "{secret}");
    }
    let shown = props(&page, "datasets/found");
    assert_eq!(shown["kind"], "images");
    assert_eq!(shown["versions"], json!({ "shown": null, "all": [] }));
    app.get(format!("{}/versions/1", url_of(&people)))
        .await
        .assert_not_found();

    Ok(())
}

/// The titles that a page of the catalog lists, how many there are, and which ones the person can only find.
async fn catalog(app: &Application, person: Option<&User>, query: &str) -> (Vec<String>, u64, Vec<bool>) {
    let request = app.get(format!("/catalog{query}"));
    let page = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };
    let shown = props(&page, "catalog");
    let listed = shown["results"]["data"].as_array().expect("a list").clone();
    for item in &listed {
        // A picture of the map would show the place.
        assert_eq!(item["picture"].is_null(), item["on_request"] == true, "{item}");
    }

    (
        listed
            .iter()
            .map(|item| item["title"].as_str().expect("a title").to_owned())
            .collect(),
        shown["results"]["total"].as_u64().expect("a total"),
        listed
            .iter()
            .map(|item| item["on_request"].as_bool().expect("a mark"))
            .collect(),
    )
}

#[laravel::test]
async fn the_catalog_finds_it_by_everything_but_its_place(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    outlined_version(
        &people.dataset,
        2,
        Kind::Vector,
        Status::Ready,
        [10.0, 40.0, 11.0, 41.0],
    )
    .await?;
    offer_to_find(&people.dataset).await?;
    let found = |only_found| (vec!["Snow depth".to_owned()], 1, vec![only_found]);
    let nothing = (Vec::new(), 0, Vec::new());

    for query in [
        "",
        "?q=winter",
        "?keyword=orchids",
        "?licence=CC+BY+4.0",
        "?kind=vector",
        "?from=2002-01-01&to=2002-02-01",
        "?q=winter&kind=vector&keyword=alps&sort=title",
    ] {
        for person in [None, Some(people.named("stranger"))] {
            assert_eq!(catalog(&app, person, query).await, found(true), "{query}");
        }
        assert_eq!(
            catalog(&app, Some(&people.colleague), query).await,
            found(false),
            "{query}"
        );
    }
    for query in ["?kind=raster", "?q=secret", "?q=summer", "?from=2010-01-01"] {
        assert_eq!(catalog(&app, None, query).await, nothing, "{query}");
    }

    // An outline can itself be the secret.
    for query in ["?bbox=0,0,90,90", "?bbox=-180,-90,180,90", "?q=winter&bbox=9,39,12,42"] {
        assert_eq!(catalog(&app, None, query).await, nothing, "{query}");
        assert_eq!(
            catalog(&app, Some(&people.colleague), query).await,
            found(false),
            "{query}"
        );
    }
    for query in ["", "?q=winter", "?bbox=0,0,90,90"] {
        let outlines = app.get(format!("/catalog/outlines{query}")).await;
        assert_eq!(
            outlines.json(),
            json!({ "type": "FeatureCollection", "features": [], "total": 0 }),
            "{query}"
        );
    }

    let choices = props(&app.get("/catalog").await, "catalog");
    assert_eq!(choices["licences"], json!(["CC BY 4.0"]));
    assert_eq!(choices["keywords"], json!(["Alps", "Orchids"]));

    Ok(())
}

#[laravel::test]
async fn nothing_but_the_catalog_and_the_page_names_it(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    let mut dataset = people.dataset.clone();
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    open(&people, None, Some(ProjectAccess::Public)).await?;
    offer_to_find(&people.dataset).await?;
    let stranger = people.named("stranger");
    let script = tokens::issue(stranger, "Script", Holder::Script, true, 30).await?;
    let assistant = tokens::issue(stranger, "Assistant", Holder::Assistant, true, 30).await?;

    for url in ["/".to_owned(), format!("/projects/{}", people.project.id)] {
        let page = app.get(&url).await;
        page.assert_ok();
        assert!(!page.text().contains("Snow depth"), "{url}");
    }
    let page = app.get("/datasets").acting_as(stranger).await;
    page.assert_ok();
    assert!(!page.text().contains("Snow depth"));

    for token in [&script, &assistant] {
        let list = app.get("/api/datasets").token(token.plain_text()).await;
        list.assert_ok();
        assert!(!list.text().contains("Snow depth"));
        app.get(format!("/api/datasets/{}", people.dataset.id))
            .token(token.plain_text())
            .await
            .assert_not_found();
        for url in ["/api/stac/search", "/api/stac/collections/datasets/items"] {
            let list = app.get(url).token(token.plain_text()).await;
            list.assert_ok();
            assert!(!list.text().contains("Snow depth"), "{url}");
        }
        app.get(format!("/api/stac/collections/datasets/items/{}", people.dataset.id))
            .token(token.plain_text())
            .await
            .assert_not_found();
    }
    let found = call(
        &app,
        assistant.plain_text(),
        "find_datasets",
        json!({ "words": "winter" }),
    )
    .await;
    assert_eq!(found["structuredContent"]["total"], 0, "{found}");
    assert!(!found.to_string().contains("Snow depth"));

    Ok(())
}

/// Otherwise private text could get into a description that everyone reads.
#[laravel::test]
async fn an_assistants_change_to_the_details_waits_for_the_owner(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut dataset = support::dataset_of(&people.owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let token = tokens::issue(&people.owner, "Test", Holder::Assistant, true, 30).await?;
    let send = json!({ "dataset_id": dataset.id, "description": "Copied" });

    offer_to_find(&dataset).await?;
    call(&app, token.plain_text(), "edit_dataset", send.clone()).await;
    let now = Dataset::find_or_fail(dataset.id).await?;
    assert_eq!(now.description, "Measured every winter.");
    assert!(now.is_open_to_others().await?);

    let mut now = now;
    update!(now { on_request: false }).await?;
    call(&app, token.plain_text(), "edit_dataset", send).await;
    assert_eq!(Dataset::find_or_fail(dataset.id).await?.description, "Copied");

    Ok(())
}

#[laravel::test]
async fn an_owner_switches_it_on_and_off(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    let url = url_of(&people);
    app.get(&url).await.assert_not_found();

    let on = json!({ "project": null, "agreed_access": null, "on_request": true });
    set(&app, &people, on.clone()).await.assert_valid(&[]);
    app.get(&url).await.assert_ok();
    let form = app.get(format!("{url}/project")).acting_as(&people.owner).await;
    assert_eq!(props(&form, "datasets/project")["dataset"]["on_request"], true);
    let page = app.get(&url).acting_as(&people.owner).await;
    assert_eq!(props(&page, "datasets/show")["owner"]["on_request"], "now");
    // Nobody else is told, although it is no secret.
    let page = app.get(&url).acting_as(&people.colleague).await;
    assert_eq!(props(&page, "datasets/show")["owner"], Value::Null);

    // Another level or a date leaves it as the form has it.
    let dated = json!({ "project": null, "agreed_access": null, "on_request": true, "public_from": null });
    set(&app, &people, dated).await.assert_valid(&[]);
    assert!(is_offered(&people).await?);

    let off = json!({ "project": null, "agreed_access": null, "on_request": false });
    set(&app, &people, off).await.assert_valid(&[]);
    app.get(&url).await.assert_not_found();
    assert_eq!(catalog(&app, None, "").await.1, 0);

    // A form that does not name it closes it, as it does with the level.
    set(&app, &people, on).await.assert_valid(&[]);
    set(&app, &people, json!({ "agreed_access": null }))
        .await
        .assert_valid(&[]);
    assert!(!is_offered(&people).await?);

    Ok(())
}

#[laravel::test]
async fn it_needs_a_released_file_that_is_not_withdrawn(app: Application) -> laravel::Result<()> {
    let (people, mut version) = ready(&app).await?;
    let on = json!({ "project": null, "agreed_access": null, "on_request": true });

    update!(version {
        withdrawn_at: laravel::now()
    })
    .await?;
    set(&app, &people, on.clone()).await.assert_invalid(&["on_request"]);
    update!(version {
        withdrawn_at: None,
        released_at: None
    })
    .await?;
    set(&app, &people, on.clone()).await.assert_invalid(&["on_request"]);
    assert!(!is_offered(&people).await?);

    update!(version {
        released_at: laravel::now()
    })
    .await?;
    set(&app, &people, on.clone()).await.assert_valid(&[]);
    // What is on already stays, so that the rest of the form can still be saved.
    update!(version {
        withdrawn_at: laravel::now()
    })
    .await?;
    set(&app, &people, on).await.assert_valid(&[]);
    assert!(is_offered(&people).await?);

    Ok(())
}

#[laravel::test]
async fn a_public_dataset_is_not_on_request(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    offer_to_find(&people.dataset).await?;
    let public = json!({
        "project": null, "agreed_access": "public", "on_request": true, "confirmed": true, "versions": [version.id],
    });
    set(&app, &people, public).await.assert_valid(&[]);
    assert!(!is_offered(&people).await?);

    // Once the day has come, the switch is off without a job.
    open_from(&people, in_days(1), None).await?;
    offer_to_find(&people.dataset).await?;
    let form = async || {
        let page = app
            .get(format!("{}/project", url_of(&people)))
            .acting_as(&people.owner)
            .await;
        props(&page, "datasets/project")["dataset"]["on_request"].clone()
    };
    assert_eq!(form().await, true);
    app.travel(2.days());
    assert_eq!(form().await, false);

    Ok(())
}

#[laravel::test]
async fn a_project_that_is_not_public_keeps_it_hidden(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    let id = people.project.id;
    let on = json!({ "project": id, "agreed_access": null, "on_request": true });
    set(&app, &people, on.clone()).await.assert_valid(&[]);
    assert!(is_offered(&people).await?);

    for (access, status) in [
        (ProjectAccess::Private, 404),
        (ProjectAccess::Shared, 404),
        (ProjectAccess::Internal, 404),
        (ProjectAccess::Public, 200),
    ] {
        open(&people, None, Some(access)).await?;
        for person in ["stranger", "staff", "project member"] {
            let page = app.get(url_of(&people)).acting_as(people.named(person)).await;
            assert_eq!(page.status(), status, "{access:?} {person}");
        }
    }

    // Whoever may not put datasets there now can only switch it off.
    let mut member = app::models::ProjectMember::query()
        .filter(app::models::ProjectMember::project_id.eq(id) & app::models::ProjectMember::user_id.eq(people.owner.id))
        .first_or_fail()
        .await?;
    update!(member { role: Role::Viewer }).await?;
    let kept = json!({ "agreed_access": null, "on_request": true });
    set(&app, &people, kept.clone()).await.assert_valid(&[]);
    assert!(is_offered(&people).await?);
    set(&app, &people, json!({ "agreed_access": null, "on_request": false }))
        .await
        .assert_valid(&[]);
    set(&app, &people, kept).await.assert_invalid(&["project"]);
    set(&app, &people, on).await.assert_not_found();
    assert!(!is_offered(&people).await?);

    Ok(())
}

#[laravel::test]
async fn it_goes_off_when_the_dataset_leaves_its_project_or_its_owner(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let (people, _) = ready(&app).await?;
    let offered_in_project = async || -> laravel::Result<()> {
        open(&people, None, Some(ProjectAccess::Public)).await?;
        offer_to_find(&people.dataset).await
    };

    // As with a level, leaving and opening are two steps.
    offered_in_project().await?;
    let leave = |on_request| json!({ "project": null, "agreed_access": null, "on_request": on_request });
    set(&app, &people, leave(true)).await.assert_invalid(&["on_request"]);
    set(&app, &people, leave(false)).await.assert_valid(&[]);
    assert!(!is_offered(&people).await?);

    offer_to_find(&people.dataset).await?;
    app.patch(format!("/admin/datasets/{}/owner", people.dataset.id))
        .form([("email", user().await?.email)])
        .acting_as(&administrator().await?)
        .await
        .assert_valid(&[]);
    assert!(!is_offered(&people).await?);

    offered_in_project().await?;
    projects::delete(&people.project).await?;
    assert!(!is_offered(&people).await?);
    app.get(url_of(&people)).await.assert_not_found();

    Ok(())
}
