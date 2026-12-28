//! What the owner of a collection sees and changes, and that nobody else does.

mod support;

use std::sync::{Arc, Mutex};

use app::models::{AccessLog, Action, Dataset, DatasetKind, DatasetVersion, Image, ImageState, Status, User};
use app::policies::Visitor;
use app::services::collections::{LICENCES, UNKNOWN_LICENCE};
use app::services::details::{self, Details};
use laravel::db;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::photos::{PLACE, archive_of, photo};
use support::{assert_hidden, dataset_of, people, user, version_of, ways_to_ask};

async fn props(app: &Application, owner: &User, dataset: &Dataset) -> Value {
    let [.., open_page] = ways_to_ask(app).await;
    let request = app.get(format!("/datasets/{}", dataset.id)).acting_as(owner);
    let page = open_page
        .into_iter()
        .fold(request, |request, (name, value)| request.header(name, value))
        .await;
    assert_eq!(page.json()["component"], "datasets/collection");
    page.json()["props"].clone()
}

#[laravel::test]
async fn a_collection_needs_a_known_licence_and_a_confirmation(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let create = async |form: Value| app.post("/datasets").acting_as(&owner).json(form).await;
    let base = json!({"title": "Walk", "kind": "images", "licence": "CC-BY-4.0", "rights_confirmed": "on"});
    for (field, value) in [
        ("licence", json!("My own words")),
        ("rights_confirmed", Value::Null),
        ("kind", json!("films")),
    ] {
        let mut form = base.clone();
        form[field] = value;
        create(form).await.assert_unprocessable().assert_invalid(&[field]);
    }

    create(base).await.assert_redirect();
    let dataset = Dataset::query().first_or_fail().await?;
    assert_eq!(dataset.kind, DatasetKind::Images);
    assert!(dataset.rights_confirmed_at.is_some());

    // Data keeps its free text, and there is nothing to confirm.
    create(json!({"title": "Snow", "licence": "My own words"}))
        .await
        .assert_redirect();
    let data = Dataset::query()
        .filter(Dataset::title.eq("Snow"))
        .first_or_fail()
        .await?;
    assert_eq!((data.kind, data.rights_confirmed_at), (DatasetKind::Data, None));
    Ok(())
}

#[laravel::test]
async fn the_page_counts_photos_and_lists_those_without_a_place(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let placed = photo(&version, "a.jpg", Some(PLACE)).await?;
    let unplaced = photo(&version, "b.jpg", None).await?;
    let mut failed = photo(&version, "c.jpg", None).await?;
    update!(failed {
        state: ImageState::Failed,
        failure_reason: "Too large"
    })
    .await?;

    let photos = props(&app, &owner, &dataset).await["photos"].clone();
    assert_eq!(photos["placed"], 1);
    assert_eq!(photos["unplaced"]["count"], 1);
    assert_eq!(photos["unplaced"]["photos"][0]["id"], json!(unplaced.id));
    assert_eq!(photos["failed"]["photos"][0]["reason"], "Too large");

    let map = app
        .get(format!("/datasets/{}/images.geojson", dataset.id))
        .acting_as(&owner)
        .await;
    map.assert_ok()
        .assert_header("content-type", "application/geo+json")
        .assert_header("cache-control", "private, no-cache");
    assert_eq!(
        map.json(),
        json!({"type": "FeatureCollection", "features": [{
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [PLACE.0, PLACE.1]},
            "properties": {
                "id": placed.id, "name": "a.jpg", "taken_at": "2024-05-31T14:03:09",
                "direction": null, "licence": "CC-BY-4.0", "state": "waiting",
                "run": placed.current_run_id,
            },
        }]})
    );
    Ok(())
}

#[laravel::test]
async fn the_page_says_how_far_covering_is_and_what_is_doubtful(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let place = |reason: &str| json!({"edges": [0.1, 0.1, 0.2, 0.2], "reason": reason});
    let mut ids = Vec::new();
    for (name, unsure) in [
        ("a.jpg", json!([])),
        ("b.jpg", json!([place("small_face")])),
        (
            "c.jpg",
            json!([place("small_face"), place("low_score"), place("low_score")]),
        ),
    ] {
        let mut image = photo(&version, name, None).await?;
        update!(image {
            state: ImageState::Cleaned
        })
        .await?;
        let run_id = image.current_run_id;
        db::query!("UPDATE image_runs SET unsure = {unsure} WHERE id = {run_id}")
            .update()
            .await?;
        ids.push((image.id, run_id));
    }
    photo(&version, "waits.jpg", Some(PLACE)).await?;

    let photos = props(&app, &owner, &dataset).await["photos"].clone();
    assert_eq!((&photos["waiting"], &photos["covered"]), (&json!(1), &json!(3)));
    assert_eq!(
        photos["unsure"],
        json!({"count": 2, "photos": [
            {"id": ids[2].0, "run": ids[2].1, "name": "c.jpg", "reasons": ["low_score", "small_face"]},
            {"id": ids[1].0, "run": ids[1].1, "name": "b.jpg", "reasons": ["small_face"]},
        ]})
    );
    Ok(())
}

#[laravel::test]
async fn the_owner_gives_a_photo_a_place(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let image = photo(&archive_of(&dataset).await?, "a.jpg", None).await?;
    let place = async |form: Value| {
        app.patch(format!("/images/{}", image.id))
            .acting_as(&owner)
            .json(form)
            .await
    };
    for (form, field) in [
        (json!({"longitude": 181, "latitude": 0}), "longitude"),
        (json!({"longitude": 0, "latitude": -91}), "latitude"),
        (json!({"longitude": 1}), "latitude"),
        (json!({"longitude": 0, "latitude": 0}), "latitude"),
    ] {
        place(form).await.assert_invalid(&[field]);
    }
    place(json!({"longitude": 16.5, "latitude": 48.5}))
        .await
        .assert_redirect_to(format!("/datasets/{}", dataset.id));

    let photos = props(&app, &owner, &dataset).await["photos"].clone();
    assert_eq!(
        (&photos["placed"], &photos["unplaced"]["count"]),
        (&json!(1), &json!(0))
    );
    Ok(())
}

#[laravel::test]
async fn copies_are_sent_with_a_tag_and_the_original_as_a_download(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let image = photo(&version, "a.jpg", None).await?;
    for size in ["small", "medium", "full"] {
        let address = format!("/images/{}/{size}", image.id);
        let copy = app.get(&address).acting_as(&owner).await;
        copy.assert_ok()
            .assert_header("content-type", "image/jpeg")
            .assert_header("cache-control", "private, no-cache");
        assert_eq!(copy.text(), format!("{size}.jpg"));
        let etag = copy.headers()["etag"].to_str().unwrap().to_owned();
        let same = app.get(&address).acting_as(&owner).header("if-none-match", etag).await;
        assert_eq!(same.status(), 304);
    }
    app.get(format!("/images/{}/large", image.id))
        .acting_as(&owner)
        .await
        .assert_not_found();

    let original = app
        .get(format!("/images/{}/original", image.id))
        .acting_as(&owner)
        .await;
    original.assert_ok();
    let disposition = original.headers()["content-disposition"].to_str().unwrap();
    assert!(disposition.starts_with("attachment"), "{disposition}");
    assert_eq!(original.text(), "original");
    assert_eq!(original.headers()["content-length"], "8");
    let log = AccessLog::query().first_or_fail().await?;
    assert_eq!(
        (log.user_id, log.version_id, log.action),
        (Some(owner.id), Some(version.id), Action::Download)
    );
    Ok(())
}

#[laravel::test]
async fn photos_of_an_archive_that_is_not_ready_are_hidden_from_the_owner_too(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut version: DatasetVersion = archive_of(&dataset).await?;
    let image = photo(&version, "a.jpg", Some(PLACE)).await?;
    update!(version {
        status: Status::Converting
    })
    .await?;

    assert_eq!(props(&app, &owner, &dataset).await["photos"]["placed"], 0);
    for path in ["small", "original"] {
        app.get(format!("/images/{}/{path}", image.id))
            .acting_as(&owner)
            .await
            .assert_not_found();
    }
    Ok(())
}

#[laravel::test]
async fn nobody_else_learns_that_a_photo_exists(app: Application) -> laravel::Result<()> {
    let mut people = people().await?;
    let version = archive_of(&people.dataset).await?;
    let image = photo(&version, "a.jpg", Some(PLACE)).await?;
    // A grant that is there somehow opens nothing.
    people.refused.push(("colleague", Some(people.colleague.clone())));
    let id = image.id.to_string();
    let etag = format!("\"{}-small.jpg\"", image.current_run_id.unwrap());
    assert_hidden(&app, &people, &id, &etag, |id| {
        ["small", "medium", "full", "original"]
            .map(|size| format!("/images/{id}/{size}"))
            .to_vec()
    })
    .await;
    let dataset = people.dataset.id.to_string();
    assert_hidden(&app, &people, &dataset, "x", |id| {
        vec![format!("/datasets/{id}"), format!("/datasets/{id}/images.geojson")]
    })
    .await;
    Ok(())
}

#[laravel::test]
async fn a_new_licence_reaches_the_photos_that_had_the_old_one(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = archive_of(&dataset).await?;
    let plain = photo(&version, "a.jpg", None).await?;
    let mut own = photo(&version, "b.jpg", None).await?;
    update!(own { licence: LICENCES[0] }).await?;

    for (licence, expected) in [
        ("CC0-1.0", Some("CC0-1.0")),
        (UNKNOWN_LICENCE, None),
        ("CC-BY-4.0", Some("CC-BY-4.0")),
    ] {
        app.patch(format!("/datasets/{}", dataset.id))
            .acting_as(&owner)
            .json(json!({"title": "Walk", "licence": licence}))
            .await
            .assert_redirect();
        assert_eq!(Image::find_or_fail(plain.id).await?.licence.as_deref(), expected);
        assert_eq!(Image::find_or_fail(own.id).await?.licence.as_deref(), Some(LICENCES[0]));
    }
    app.patch(format!("/datasets/{}", dataset.id))
        .acting_as(&owner)
        .json(json!({"title": "Walk", "licence": "My own words"}))
        .await
        .assert_invalid(&["licence"]);
    Ok(())
}

#[laravel::test]
async fn overlapping_edits_leave_one_licence(_app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let visitor = Visitor::in_browser(Some(owner));
    let version = archive_of(&dataset).await?;
    let photo = photo(&version, "a.jpg", None).await?;
    let form = |licence: &str| serde_json::from_value::<Details>(json!({"title": "Walk", "licence": licence}));

    // Both requests load the dataset before either saves.
    let (mut first, mut second) = (
        Dataset::find_or_fail(dataset.id).await?,
        Dataset::find_or_fail(dataset.id).await?,
    );
    let before = second.licence.clone();
    details::save(&visitor, &mut first, form("CC0-1.0")?).await?;
    details::save(&visitor, &mut second, form(&before)?).await?;

    let licence = Dataset::find_or_fail(dataset.id).await?.licence;
    assert_eq!(licence, before);
    assert_eq!(Image::find_or_fail(photo.id).await?.licence, Some(licence));
    Ok(())
}

#[laravel::test]
async fn a_collection_does_not_open_to_assistants(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    archive_of(&dataset).await?;

    app.put(format!("/datasets/{}/assistants", dataset.id))
        .acting_as(&owner)
        .json(json!({"open": true}))
        .await
        .assert_invalid(&["open"]);
    assert!(!Dataset::find_or_fail(dataset.id).await?.open_to_assistants);
    Ok(())
}

/// Whatever is read last can be newer. With the photos of a moment ago and a version that is ready by now, the page would
/// neither show the photos nor ask again. A test runs in one transaction, so it can only look at the order.
#[laravel::test]
async fn a_page_reads_whether_the_file_is_ready_before_what_it_holds(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let collection = dataset_of(&owner).await?;
    photo(&archive_of(&collection).await?, "a.jpg", Some(PLACE)).await?;
    let dataset = dataset_of(&owner).await?;
    version_of(&dataset).await?;
    let queries = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&queries);
    db::listen(move |query| seen.lock().unwrap().push(query.sql.to_lowercase()));

    let collection = format!("/datasets/{}", collection.id);
    let page = format!("/datasets/{}", dataset.id);
    let version = format!("{page}/versions/1");
    for (address, table) in [
        (collection, "images"),
        (page, "dataset_versions"),
        (version, "dataset_versions"),
    ] {
        queries.lock().unwrap().clear();
        app.get(address).acting_as(&owner).await.assert_ok();

        let queries = queries.lock().unwrap();
        let position = |table: &str, asks_for_status: bool| {
            queries.iter().position(|sql| {
                sql.split_once(&format!(" from \"{table}\" where "))
                    .is_some_and(|(_, conditions)| conditions.contains("\"status\"") == asks_for_status)
            })
        };
        // The newest version whatever its state, and then only what is ready.
        let (state, held) = (position("dataset_versions", false), position(table, true));
        assert!(state.is_some() && held.is_some() && state < held, "{queries:#?}");
        if table == "images" {
            // The page also asks again while photos wait to be covered, so it counts those first.
            assert!(queries[held.unwrap()].starts_with("select count(*)"), "{queries:#?}");
        }
    }
    Ok(())
}
