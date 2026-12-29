//! STAC: programs find exactly the datasets that the person behind them may open.
mod support;

use app::models::{AccessLog, Action, Dataset, DatasetKind, DatasetVersion, Kind, Status, User};
use app::services::tokens::Holder;
use laravel::db::Condition;
use laravel::model::{create, update};
use laravel::storage;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use serde_json::Value;
use support::assistants::token;
use support::levels::{OPENED, Right, UNRELEASED, WITHDRAWN, arrange, hold_all_back, levels};
use support::{dataset_of, grant, in_days, outlined_version, people, user};

const ITEMS: &str = "/api/stac/collections/datasets/items";
const SEARCH: &str = "/api/stac/search";

async fn secret(user: &User, holder: Holder) -> laravel::Result<String> {
    Ok(token(user, holder).await?.plain_text().to_owned())
}

/// A dataset with a released version whose outline is this box.
async fn found(owner: &User, title: &str, bounds: [f64; 4]) -> laravel::Result<Dataset> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset { title: title }).await?;
    outlined_version(&dataset, 1, Kind::Raster, Status::Ready, bounds).await?;
    Ok(dataset)
}

async fn get(app: &Application, secret: Option<&str>, url: &str) -> Value {
    let request = app.get(url);
    let response = match secret {
        Some(secret) => request.token(secret).await,
        None => request.await,
    };
    response.assert_ok();
    response.json()
}

async fn post(app: &Application, secret: Option<&str>, body: Value) -> Value {
    let request = app.post(SEARCH).json(body);
    let response = match secret {
        Some(secret) => request.token(secret).await,
        None => request.await,
    };
    response.assert_ok();
    response.json()
}

fn titles(answer: &Value) -> Vec<String> {
    let mut titles: Vec<String> = answer["features"]
        .as_array()
        .expect("features")
        .iter()
        .map(|item| item["properties"]["title"].as_str().expect("a title").to_owned())
        .collect();
    titles.sort();
    titles
}

/// The path of a link, which names the address of the app.
fn path(href: &str) -> &str {
    &href[href.find("/api/").expect("a link into the API")..]
}

fn link<'a>(answer: &'a Value, rel: &str) -> Option<&'a Value> {
    answer["links"].as_array()?.iter().find(|link| link["rel"] == rel)
}

async fn remove(which: Condition) -> laravel::Result<()> {
    let ids: Vec<_> = Dataset::query()
        .filter(which.clone())
        .get()
        .await?
        .into_iter()
        .map(|dataset| dataset.id)
        .collect();
    DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.is_in(ids))
        .delete()
        .await?;
    Dataset::query().filter(which).delete().await?;
    Ok(())
}

#[laravel::test]
async fn each_person_gets_and_counts_only_their_datasets(app: Application) -> laravel::Result<()> {
    hold_all_back().await?;
    for (situation, rights) in levels() {
        let people = people().await?;
        let dataset = &people.dataset;
        outlined_version(dataset, 1, Kind::Raster, Status::Ready, [1.0, 2.0, 3.0, 4.0]).await?;
        arrange(&situation, &people).await?;
        let id = dataset.id.to_string();

        for (who, person) in people.everyone() {
            // A disabled account's token is refused, which `tokens.rs` tests.
            if person.is_some_and(|person| person.disabled_at.is_some()) {
                continue;
            }
            let secret = match person {
                Some(person) => Some(secret(person, Holder::Script).await?),
                None => None,
            };
            let secret = secret.as_deref();
            // An opening by an administrator holds in the browser only.
            let by_opening = situation == OPENED && who == "administrator";
            let sees = rights[who] >= Right::See && !by_opening && situation != WITHDRAWN && situation != UNRELEASED;
            let case = format!("{who} ({situation})");

            app.travel(1.minutes());
            for answer in [
                get(&app, secret, &format!("{ITEMS}?limit=100")).await,
                get(&app, secret, &format!("{SEARCH}?ids={id}")).await,
                post(&app, secret, json!({ "ids": [id], "bbox": [0, 0, 5, 5] })).await,
            ] {
                let listed = answer["features"]
                    .as_array()
                    .expect("features")
                    .iter()
                    .any(|item| item["id"] == json!(id));
                assert_eq!(listed, sees, "{case}");
                let returned = answer["features"].as_array().map(Vec::len);
                assert_eq!(answer["numberMatched"].as_u64(), returned.map(|n| n as u64), "{case}");
            }

            let item = app.get(format!("{ITEMS}/{id}"));
            let item = match secret {
                Some(secret) => item.token(secret).await,
                None => item.await,
            };
            assert_eq!(item.status().as_u16(), if sees { 200 } else { 404 }, "{case}");
        }

        hold_all_back().await?;
        remove(Dataset::id.is_not_in(Vec::<Uuid>::new())).await?;
    }

    Ok(())
}

#[laravel::test]
async fn an_assistant_gets_only_what_its_owner_allows(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let mut allowed = found(&ada, "Allowed", [1.0, 2.0, 3.0, 4.0]).await?;
    update!(allowed {
        open_to_assistants: true
    })
    .await?;
    found(&ada, "Not allowed", [1.0, 2.0, 3.0, 4.0]).await?;
    let assistant = secret(&ada, Holder::Assistant).await?;

    let answer = get(&app, Some(&assistant), SEARCH).await;
    assert_eq!(titles(&answer), ["Allowed"]);
    assert_eq!(answer["numberMatched"], 1);

    Ok(())
}

#[laravel::test]
async fn photo_collections_and_hidden_versions_are_left_out(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = secret(&ada, Holder::Script).await?;
    found(&ada, "Shown", [1.0, 2.0, 3.0, 4.0]).await?;

    let mut photos = found(&ada, "Photos", [1.0, 2.0, 3.0, 4.0]).await?;
    update!(photos {
        kind: DatasetKind::Images
    })
    .await?;
    dataset_of(&ada).await?;
    // Also the version before it does not take the place of a withdrawn one.
    let withdrawn = found(&ada, "Withdrawn", [1.0, 2.0, 3.0, 4.0]).await?;
    outlined_version(&withdrawn, 2, Kind::Raster, Status::Ready, [1.0, 2.0, 3.0, 4.0]).await?;
    let mut newest = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(withdrawn.id) & DatasetVersion::number.eq(2))
        .first_or_fail()
        .await?;
    update!(newest {
        withdrawn_at: laravel::now()
    })
    .await?;

    let answer = get(&app, Some(&script), ITEMS).await;
    assert_eq!(titles(&answer), ["Shown"]);
    assert_eq!(answer["numberMatched"], 1);
    app.get(format!("{ITEMS}/{}", withdrawn.id))
        .token(&script)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn paging_gives_each_dataset_once_while_others_are_added(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = secret(&ada, Holder::Script).await?;
    for number in 0..5 {
        found(&ada, &format!("Dataset {number}"), [1.0, 2.0, 3.0, 4.0]).await?;
    }
    let expected: Vec<_> = (0..5).map(|number| format!("Dataset {number}")).collect();

    for by_post in [false, true] {
        let mut answer = if by_post {
            post(&app, Some(&script), json!({ "limit": 2, "bbox": [0, 0, 5, 5] })).await
        } else {
            get(&app, Some(&script), &format!("{ITEMS}?limit=2&bbox=0,0,5,5")).await
        };
        let mut seen = titles(&answer);
        let mut added = false;
        while let Some(next) = link(&answer, "next").cloned() {
            if !added {
                app.travel(1.minutes());
                let later = found(&ada, &format!("Later {by_post}"), [1.0, 2.0, 3.0, 4.0]).await?;
                assert!(
                    later.created_at
                        > Dataset::query()
                            .filter(Dataset::title.eq("Dataset 0"))
                            .first_or_fail()
                            .await?
                            .created_at
                );
                added = true;
            }
            let href = next["href"].as_str().expect("an address");
            answer = if by_post {
                assert_eq!(next["method"], "POST");
                post(&app, Some(&script), next["body"].clone()).await
            } else {
                get(&app, Some(&script), path(href)).await
            };
            assert!(titles(&answer).len() <= 2);
            seen.extend(titles(&answer));
        }
        seen.sort();
        assert_eq!(seen, expected, "by POST: {by_post}");
        remove(Dataset::title.eq(format!("Later {by_post}"))).await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_search_narrows_by_place_and_time(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = secret(&ada, Holder::Script).await?;
    found(&ada, "Fiji", [177.0, -19.0, 179.0, -16.0]).await?;
    found(&ada, "Samoa", [-173.0, -15.0, -171.0, -13.0]).await?;
    let mut vienna = found(&ada, "Vienna", [16.2, 48.1, 16.6, 48.3]).await?;
    update!(vienna {
        covers_from: Some("2001-03-01".parse::<Date>()?),
        covers_to: Some("2001-05-31".parse::<Date>()?),
    })
    .await?;
    let search = async |query: &str| titles(&get(&app, Some(&script), &format!("{SEARCH}?{query}")).await);

    assert_eq!(search("bbox=178,-20,-170,-10").await, ["Fiji", "Samoa"]);
    // Heights do not count.
    assert_eq!(search("bbox=16,48,0,17,49,100").await, ["Vienna"]);
    assert_eq!(search("datetime=../2001-03-01T00:00:00Z").await, ["Vienna"]);
    assert_eq!(
        search("datetime=2001-05-31T23:00:00Z/2001-07-01T00:00:00Z").await,
        ["Vienna"]
    );
    assert_eq!(
        search("datetime=2001-06-01T00:00:00Z/2001-07-01T00:00:00Z").await,
        Vec::<String>::new()
    );
    // A dataset without a time has the day of its release.
    assert_eq!(search("datetime=2001-06-01T00:00:00Z/..").await, ["Fiji", "Samoa"]);
    let today = laravel::now().timestamp();
    assert_eq!(search(&format!("datetime={today}")).await, ["Fiji", "Samoa"]);
    assert_eq!(search("collections=datasets&bbox=16,48,17,49").await, ["Vienna"]);
    assert_eq!(search("collections=other").await, Vec::<String>::new());
    assert_eq!(search("ids=not-an-id").await, Vec::<String>::new());

    let triangle = json!({ "type": "Polygon", "coordinates": [[[16, 48], [17, 48], [17, 49], [16, 48]]] });
    let answer = post(&app, Some(&script), json!({ "intersects": triangle })).await;
    assert_eq!(titles(&answer), ["Vienna"]);
    let answer = post(
        &app,
        Some(&script),
        json!({ "intersects": { "type": "Point", "coordinates": [178, -17] } }),
    )
    .await;
    assert_eq!(titles(&answer), ["Fiji"]);

    for extra in [
        json!({ "type": "Point", "Coordinates": "x", "coordinates": [178, -17] }),
        json!({ "type": "Point", "Coordinates": [900, 900], "coordinates": [178, -17] }),
        json!({ "type": "Point", "coordinates": [178, -17], "crs": { "type": "name", "properties": { "name": "EPSG:3857" } } }),
    ] {
        let answer = post(&app, Some(&script), json!({ "intersects": extra })).await;
        assert_eq!(titles(&answer), ["Fiji"], "{extra}");
    }

    for wrong in [
        "bbox=1,2,3",
        "bbox=1,2,3,x",
        "bbox=0,50,1,40",
        "datetime=2001",
        "datetime=2001-01-01T12:00:00%2B0100",
        "datetime=2001-01-01T12:00:00,5Z",
        "datetime=../..",
        "datetime=2002-01-01T00:00:00Z/2001-01-01T00:00:00Z",
        "limit=0",
        "limit=many",
        "token=nonsense",
        "token=0000-01-01T00:00:00Z~01a2bf04-fae1-7f39-bc7b-53149182cced",
        "datetime=0000-01-01T00:00:00Z",
        "datetime=../0000-06-01T00:00:00Z",
        "datetime=0000-01-01T00:00:00%2B01:00/..",
        "intersects=nonsense",
        "bbox=1,2,3,4&intersects=%7B%22type%22%3A%22Point%22%2C%22coordinates%22%3A%5B1%2C2%5D%7D",
    ] {
        let response = app.get(format!("{SEARCH}?{wrong}")).token(&script).await;
        assert_eq!(response.status().as_u16(), 400, "{wrong}");
    }
    for wrong in [
        json!([]),
        json!({ "bbox": "1,2,3,4" }),
        json!({ "ids": "one" }),
        json!({ "limit": -1 }),
        json!({ "datetime": 2001 }),
        json!({ "datetime": "0000-01-01T00:00:00Z" }),
        // A ring that crosses itself, which would be costly to repair.
        json!({ "intersects": { "type": "Polygon", "coordinates": [[[1, 1], [2, 2], [2, 1], [1, 2], [1, 1]]] } }),
        // PostGIS reads keys without regard to case, so only the checked ones may reach it.
        json!({ "intersects": { "type": "Polygon", "Coordinates": [[[1, 1], [2, 1], [2, 2], [1, 1]]] } }),
        json!({ "intersects": { "type": "Polygon", "coordinates": [[[1, 1], [2, 2]]] } }),
        json!({ "intersects": { "type": "Point", "coordinates": [500, 2] } }),
        json!({ "intersects": { "type": "Circle", "coordinates": [1, 2] } }),
    ] {
        let response = app.post(SEARCH).json(wrong.clone()).token(&script).await;
        assert_eq!(response.status().as_u16(), 400, "{wrong}");
    }
    // Also a large limit is fine, and capped.
    assert_eq!(search("limit=100000").await.len(), 3);

    Ok(())
}

/// Checks a document against schemas of the folder `tests/stac`, without asking the network.
fn valid(schema: &str, document: &Value) {
    let read = |name: &str| -> Value {
        let file = format!("{}/tests/stac/{name}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(file).expect("a schema")).expect("JSON")
    };
    let stac = "https://schemas.stacspec.org/v1.1.0";
    let item = [
        "item",
        "basics",
        "common",
        "datetime",
        "instrument",
        "licensing",
        "provider",
        "bands",
        "data-values",
    ];
    let mut resources = vec![
        ("https://geojson.org/schema/Feature.json".to_owned(), read("Feature")),
        ("https://geojson.org/schema/Geometry.json".to_owned(), read("Geometry")),
    ];
    for name in item {
        resources.push((format!("{stac}/item-spec/json-schema/{name}.json"), read(name)));
    }
    let root = match schema {
        "item" => format!("{stac}/item-spec/json-schema/item.json"),
        "collection" => format!("{stac}/collection-spec/json-schema/collection.json"),
        "catalog" => format!("{stac}/catalog-spec/json-schema/catalog.json"),
        other => format!("https://stac-extensions.github.io/{other}"),
    };
    if matches!(schema, "collection" | "catalog") {
        resources.push((root.clone(), read(schema)));
    }
    for (address, name) in [("file/v2.1.0", "file"), ("scientific/v1.0.0", "scientific")] {
        resources.push((
            format!("https://stac-extensions.github.io/{address}/schema.json"),
            read(name),
        ));
    }

    let registry = jsonschema::Registry::new()
        .extend(resources)
        .expect("addresses")
        .prepare()
        .expect("schemas");
    let options = jsonschema::options().with_registry(&registry);
    let validator = options.build(&json!({ "$ref": root })).expect("a schema");
    let errors: Vec<_> = validator
        .iter_errors(document)
        .map(|error| format!("{}: {error}", error.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{schema}: {errors:?}\n{document:#}");
}

#[laravel::test]
async fn answers_follow_the_schemas(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = secret(&ada, Holder::Script).await?;
    let mut full = found(&ada, "Full", [16.2, 48.1, 16.6, 48.3]).await?;
    update!(full {
        description: "Measured every winter.",
        keywords: "snow\nalps",
        licence: "CC BY 4.0",
        source_doi: Some("10.5281/zenodo.1".to_owned()),
    })
    .await?;
    // No description, keywords or outline, and a licence in the owner's words.
    let mut bare = dataset_of(&ada).await?;
    update!(bare {
        description: "",
        licence: "Ask me first.",
    })
    .await?;
    create!(DatasetVersion {
        dataset_id: bare.id,
        number: 1,
        kind: Kind::Vector,
        status: Status::Ready,
        original_key: "originals/test",
        original_name: "cities.gpkg",
        size_bytes: 7,
        checksum: Some("ab".repeat(32)),
        released_at: in_days(0),
    })
    .await?;

    let landing = get(&app, None, "/api/stac").await;
    valid("catalog", &landing);
    for rel in ["self", "root", "conformance", "data", "search", "service-desc"] {
        assert!(link(&landing, rel).is_some(), "{rel}");
    }
    let conforms = get(&app, None, "/api/stac/conformance").await;
    assert_eq!(conforms["conformsTo"], landing["conformsTo"]);
    let collections = get(&app, None, "/api/stac/collections").await;
    valid("collection", &collections["collections"][0]);
    valid("collection", &get(&app, None, "/api/stac/collections/datasets").await);
    assert_eq!(get(&app, None, "/api/stac/api").await["openapi"], "3.0.3");

    let response = app.get(ITEMS).token(&script).await;
    response
        .assert_ok()
        .assert_header("content-type", "application/geo+json");
    let answer = response.json();
    assert_eq!(answer["type"], "FeatureCollection");
    assert_eq!(answer["numberReturned"], 2);
    assert!(link(&answer, "self").is_some());
    for item in answer["features"].as_array().expect("features") {
        valid("item", item);
        valid("file/v2.1.0/schema.json", item);
    }

    let item = get(&app, Some(&script), &format!("{ITEMS}/{}", full.id)).await;
    valid("scientific/v1.0.0/schema.json", &item);
    assert_eq!(item["bbox"], json!([16.2, 48.1, 16.6, 48.3]));
    assert_eq!(item["geometry"]["type"], "Polygon");
    assert_eq!(item["properties"]["license"], "CC-BY-4.0");
    assert_eq!(item["properties"]["keywords"], json!(["snow", "alps"]));
    assert_eq!(item["properties"]["sci:doi"], "10.5281/zenodo.1");
    assert!(
        link(&item, "alternate").expect("the page")["href"]
            .as_str()
            .expect("an address")
            .ends_with(&format!("/datasets/{}", full.id))
    );

    for (licence, spdx) in [
        ("CC BY 3.0", "CC-BY-3.0"),
        ("CC BY-NC-ND 2.5", "CC-BY-NC-ND-2.5"),
        ("CC BY me", "other"),
    ] {
        update!(bare {
            licence: licence,
            source_doi: Some("10.1000.10/x".to_owned())
        })
        .await?;
        let item = get(&app, Some(&script), &format!("{ITEMS}/{}", bare.id)).await;
        assert_eq!(item["properties"]["license"], spdx);
        assert_eq!(item["properties"].get("sci:doi"), None);
        valid("item", &item);
    }
    update!(bare {
        licence: "Ask me first."
    })
    .await?;

    let item = get(&app, Some(&script), &format!("{ITEMS}/{}", bare.id)).await;
    assert_eq!(item["geometry"], Value::Null);
    assert_eq!(item["properties"]["license"], "other");
    assert_eq!(item["properties"]["geotrove:licence"], "Ask me first.");
    let asset = &item["assets"]["original"];
    assert_eq!(asset["title"], "cities.gpkg");
    assert_eq!(asset["type"], "application/geopackage+sqlite3");
    assert_eq!(asset["file:size"], 7);
    assert_eq!(asset["file:checksum"], format!("1220{}", "ab".repeat(32)));

    Ok(())
}

#[laravel::test]
async fn a_program_downloads_what_it_found_and_the_owner_sees_it(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let dataset = found(&ada, "Snow", [1.0, 2.0, 3.0, 4.0]).await?;
    grant(&dataset, &ben, None).await?;
    let mut version = DatasetVersion::query().first_or_fail().await?;
    update!(version {
        original_key: format!("originals/{}", version.id),
    })
    .await?;
    storage::disk("s3")?.put(&version.original_key, "x").await?;
    let reader = secret(&ben, Holder::Script).await?;

    let item = get(&app, Some(&reader), &format!("{ITEMS}/{}", dataset.id)).await;
    let href = item["assets"]["original"]["href"].as_str().expect("an address");
    let download = app.get(path(href)).token(&reader).await;
    download.assert_ok();
    assert_eq!(download.bytes().as_ref(), b"x".as_slice());
    let actions: Vec<_> = AccessLog::query()
        .order_by(AccessLog::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|entry| (entry.user_id, entry.action))
        .collect();
    assert_eq!(
        actions,
        [(Some(ben.id), Action::Open), (Some(ben.id), Action::Download)]
    );

    Ok(())
}

#[laravel::test]
async fn a_collection_of_shapes_is_searched_shape_by_shape(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let script = secret(&ada, Holder::Script).await?;
    // The outline of a file with a single point has no area, where GEOS fails on parts that overlap.
    for x in [1.05, 1.5, 1.95] {
        found(&ada, "Here", [x, 1.2, x, 1.2]).await?;
    }
    found(&ada, "There", [30.0, 30.0, 30.0, 30.0]).await?;
    let triangles: Vec<_> = (0..10)
        .map(|step| {
            let x = f64::from(step) / 10.0;
            json!({ "type": "Polygon", "coordinates": [[[x, 0.0], [x + 2.0, 0.0], [x + 1.0, 3.0], [x, 0.0]]] })
        })
        .collect();
    let collection =
        |geometries: &[Value]| json!({ "intersects": { "type": "GeometryCollection", "geometries": geometries } });

    let answer = post(&app, Some(&script), collection(&triangles)).await;
    assert_eq!(titles(&answer), ["Here", "Here", "Here"]);

    let many = vec![triangles[0].clone(); 101];
    let response = app.post(SEARCH).json(collection(&many)).token(&script).await;
    assert_eq!(response.status().as_u16(), 400);

    Ok(())
}
