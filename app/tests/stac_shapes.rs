//! STAC: a search by a shape, and the limits that keep a stranger's shape cheap.
mod support;

use std::time::Duration;

use app::models::{Dataset, Kind, Status, User};
use app::policies::Visitor;
use app::services::places::Person;
use app::services::shapes::{self, Searches};
use app::settings::{self, SearchSeconds};
use laravel::db;
use laravel::feature;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::{dataset_of, outlined_version, user};

const SEARCH: &str = "/api/stac/search";

async fn found(owner: &User, title: &str, bounds: [f64; 4]) -> laravel::Result<Dataset> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset { title: title }).await?;
    outlined_version(&dataset, 1, Kind::Raster, Status::Ready, bounds).await?;
    Ok(dataset)
}

fn guest(network: &str) -> Person {
    Person::of(&Visitor::in_browser(None), network)
}

async fn three(owner: &User) -> laravel::Result<()> {
    found(owner, "Austria", [9.5, 46.4, 17.2, 49.0]).await?;
    found(owner, "Iceland", [-24.5, 63.3, -13.5, 66.6]).await?;
    found(owner, "Kenya", [33.9, -4.7, 41.9, 5.0]).await?;
    Ok(())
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

fn in_address(shape: &Value) -> String {
    let text = shape.to_string();
    let encoded = percent_encoding::utf8_percent_encode(&text, percent_encoding::NON_ALPHANUMERIC);
    format!("{SEARCH}?intersects={encoded}")
}

async fn by_shape(app: &Application, owner: &User, shape: &Value) -> Vec<String> {
    let posted = app
        .post(SEARCH)
        .json(json!({ "intersects": shape }))
        .acting_as(owner)
        .await;
    posted.assert_ok();
    let got = app.get(in_address(shape)).acting_as(owner).await;
    got.assert_ok();
    let (posted, got): (Value, Value) = (posted.json(), got.json());
    assert_eq!(titles(&posted), titles(&got), "{shape}");
    titles(&posted)
}

fn square(west: f64, south: f64, east: f64, north: f64) -> Value {
    json!([[
        [west, south],
        [east, south],
        [east, north],
        [west, north],
        [west, south]
    ]])
}

#[laravel::test]
async fn every_kind_of_shape_finds_what_it_touches(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    three(&owner).await?;

    for (shape, expected) in [
        (json!({ "type": "Point", "coordinates": [16.4, 48.2] }), vec!["Austria"]),
        // A height is allowed and changes nothing.
        (
            json!({ "type": "Point", "coordinates": [16.4, 48.2, 200.0] }),
            vec!["Austria"],
        ),
        (
            json!({ "type": "MultiPoint", "coordinates": [[16.4, 48.2], [36.8, -1.3]] }),
            vec!["Austria", "Kenya"],
        ),
        (
            json!({ "type": "LineString", "coordinates": [[-20.0, 65.0], [12.0, 47.0]] }),
            vec!["Austria", "Iceland"],
        ),
        (
            json!({ "type": "MultiLineString", "coordinates": [[[30.0, 0.0], [45.0, 0.0]], [[-30.0, 65.0], [0.0, 65.0]]] }),
            vec!["Iceland", "Kenya"],
        ),
        // Its box covers Austria, and the triangle itself does not.
        (
            json!({ "type": "Polygon", "coordinates": [[[0.0, 0.0], [30.0, 0.0], [30.0, 70.0], [0.0, 0.0]]] }),
            vec![],
        ),
        (
            json!({ "type": "MultiPolygon", "coordinates": [square(10.0, 47.0, 11.0, 48.0), square(35.0, 0.0, 36.0, 1.0)] }),
            vec!["Austria", "Kenya"],
        ),
        (
            json!({ "type": "GeometryCollection", "geometries": [
                { "type": "Point", "coordinates": [36.8, -1.3] },
                { "type": "Polygon", "coordinates": square(-20.0, 64.0, -19.0, 65.0) },
            ] }),
            vec!["Iceland", "Kenya"],
        ),
    ] {
        assert_eq!(by_shape(&app, &owner, &shape).await, expected, "{shape}");
    }

    // The outline of a single place has no area, and is found by that place.
    found(&owner, "Station", [55.5, -20.25, 55.5, -20.25]).await?;
    let place = json!({ "type": "Point", "coordinates": [55.5, -20.25] });
    assert_eq!(by_shape(&app, &owner, &place).await, vec!["Station"]);

    // Whoever may not open a dataset does not find it by any shape.
    let stranger = user().await?;
    let everywhere = json!({ "type": "Polygon", "coordinates": square(-180.0, -90.0, 180.0, 90.0) });
    assert!(by_shape(&app, &stranger, &everywhere).await.is_empty());

    Ok(())
}

#[laravel::test]
async fn the_next_page_keeps_the_shape(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    three(&owner).await?;
    let shape = json!({ "type": "MultiPoint", "coordinates": [[16.4, 48.2], [36.8, -1.3]] });

    let first: Value = app
        .get(format!("{}&limit=1", in_address(&shape)))
        .acting_as(&owner)
        .await
        .json();
    assert_eq!(first["numberMatched"], 2);
    let next = first["links"]
        .as_array()
        .expect("links")
        .iter()
        .find(|link| link["rel"] == "next")
        .expect("a next page")["href"]
        .as_str()
        .expect("an address")
        .to_owned();
    let second: Value = app
        .get(&next[next.find("/api/").expect("the API")..])
        .acting_as(&owner)
        .await
        .json();
    assert_eq!(second["numberReturned"], 1);
    assert_ne!(titles(&first), titles(&second));

    Ok(())
}

#[laravel::test]
async fn a_shape_that_cannot_be_searched_is_refused(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    three(&owner).await?;
    let line: Vec<_> = (0..=shapes::MAX_POSITIONS)
        .map(|i| json!([i as f64 / 100.0, 0.0]))
        .collect();

    for shape in [
        json!("Point"),
        json!({ "type": "Circle", "coordinates": [1, 2] }),
        json!({ "type": "Feature", "geometry": null }),
        json!({ "type": "Point" }),
        json!({ "type": "Point", "coordinates": [181, 0] }),
        json!({ "type": "Point", "coordinates": [0, 91] }),
        json!({ "type": "Point", "coordinates": ["1", "2"] }),
        json!({ "type": "LineString", "coordinates": [[1, 2]] }),
        json!({ "type": "MultiPoint", "coordinates": [] }),
        json!({ "type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 1]]] }),
        // A bow tie crosses itself.
        json!({ "type": "Polygon", "coordinates": [[[0, 0], [1, 1], [1, 0], [0, 1], [0, 0]]] }),
        json!({ "type": "GeometryCollection", "geometries": [{ "type": "GeometryCollection", "geometries": [] }] }),
        json!({ "type": "LineString", "coordinates": line }),
    ] {
        let response = app
            .post(SEARCH)
            .json(json!({ "intersects": shape }))
            .acting_as(&owner)
            .await;
        assert_eq!(response.status().as_u16(), 400, "{shape}");
    }
    let point = json!({ "type": "Point", "coordinates": [1, 2] });
    // STAC allows one of the two.
    let both = app
        .post(SEARCH)
        .json(json!({ "intersects": point, "bbox": [0, 0, 1, 1] }))
        .acting_as(&owner)
        .await;
    assert_eq!(both.status().as_u16(), 400);
    // Only an address has a shape as text.
    let text = app
        .post(SEARCH)
        .json(json!({ "intersects": point.to_string() }))
        .acting_as(&owner)
        .await;
    assert_eq!(text.status().as_u16(), 400);
    let broken = app.get(format!("{SEARCH}?intersects=%7B")).acting_as(&owner).await;
    assert_eq!(broken.status().as_u16(), 400);

    Ok(())
}

#[laravel::test]
async fn only_a_few_searches_by_a_shape_run_at_once(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    three(&owner).await?;
    feature::activate_with(
        settings::search_seconds,
        SearchSeconds::try_from(1u64).expect("one second"),
    )
    .await?;
    let searches = app.resolve::<Searches>().await;
    let mut taken = Vec::new();
    // One network alone cannot take all that guests may have.
    for network in ["203.0.113.1", "203.0.113.2"] {
        while let Some(place) = searches.place(&guest(network), Duration::ZERO).await? {
            taken.push(place);
        }
    }
    let body = json!({ "intersects": { "type": "Point", "coordinates": [16.4, 48.2] } });

    app.post(SEARCH).json(body.clone()).await.assert_status(429);
    // One place stays for people with an account.
    app.post(SEARCH).json(body.clone()).acting_as(&owner).await.assert_ok();
    // Other searches need none.
    app.post(SEARCH).json(json!({ "bbox": [0, 0, 1, 1] })).await.assert_ok();
    drop(taken);
    app.post(SEARCH).json(body).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn nobody_takes_all_places_for_searches_by_a_shape(app: Application) -> laravel::Result<()> {
    let (one, other) = (user().await?, user().await?);
    feature::activate_with(
        settings::search_seconds,
        SearchSeconds::try_from(1u64).expect("one second"),
    )
    .await?;
    let searches = app.resolve::<Searches>().await;
    let person = Person::of(&Visitor::in_browser(Some(one.clone())), "203.0.113.1");
    let mut taken = Vec::new();
    while let Some(place) = searches.place(&person, Duration::ZERO).await? {
        taken.push(place);
    }
    let body = json!({ "intersects": { "type": "Point", "coordinates": [16.4, 48.2] } });

    app.post(SEARCH)
        .json(body.clone())
        .acting_as(&one)
        .await
        .assert_status(429);
    app.post(SEARCH).json(body.clone()).acting_as(&other).await.assert_ok();
    app.post(SEARCH).json(body).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_caller_who_hangs_up_keeps_the_place_until_the_search_ends(app: Application) -> laravel::Result<()> {
    let searches = app.resolve::<Searches>().await;
    let caller = guest("203.0.113.1");
    let place = searches.place(&caller, Duration::ZERO).await?.expect("a place");
    let mut others = Vec::new();
    while let Some(other) = searches.place(&caller, Duration::ZERO).await? {
        others.push(other);
    }

    let search = shapes::holding(place, async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        Ok(())
    });
    // The caller is gone before the search is done.
    assert!(tokio::time::timeout(Duration::from_millis(50), search).await.is_err());
    assert!(searches.place(&caller, Duration::ZERO).await?.is_none());
    assert!(searches.place(&caller, Duration::from_secs(5)).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn a_search_that_runs_too_long_is_stopped(_app: Application) -> laravel::Result<()> {
    let slow = shapes::within(Duration::from_millis(50), async || {
        db::query!("SELECT pg_sleep(2)::text").scalar::<String>().await?;
        Ok(())
    })
    .await?;
    assert!(slow.is_none());

    // The connection still serves afterwards.
    let quick = shapes::within(Duration::from_secs(5), async || Ok(1)).await?;
    assert_eq!(quick, Some(1));

    Ok(())
}
