//! The catalog: what people find there, and that nobody finds or counts what they may not see.

mod support;

use app::models::{Dataset, DatasetVersion, Kind, Status, User};
use laravel::db;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::{DECOY, dataset_of, grant, outlined_version as version, people, user};

async fn named(owner: &User, title: &str, description: &str, keywords: &str) -> laravel::Result<Dataset> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        title: title,
        description: description,
        keywords: keywords,
    })
    .await?;
    Ok(dataset)
}

async fn shown(app: &Application, person: Option<&User>, url: &str) -> laravel::Result<(Vec<String>, u64)> {
    let request = app.get(url);
    let response = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };
    let page = response.assert_inertia();
    page.component("catalog");
    let titles = page
        .prop("results.data")
        .and_then(Value::as_array)
        .expect("a list of results")
        .iter()
        .map(|item| item["title"].as_str().expect("a title").to_owned())
        .collect();
    let total = page.prop("results.total").and_then(Value::as_u64).expect("a total");
    Ok((titles, total))
}

/// The titles of the outlines and the total.
async fn outlined(app: &Application, person: Option<&User>, query: &str) -> (Vec<String>, u64) {
    let request = app
        .get(format!("/catalog/outlines{query}"))
        .header("accept", "application/json");
    let response = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };
    response.assert_ok();
    let body = response.json();
    assert_eq!(body["type"], "FeatureCollection");
    let titles = body["features"]
        .as_array()
        .expect("features")
        .iter()
        .map(|feature| feature["properties"]["title"].as_str().expect("a title").to_owned())
        .collect();
    (titles, body["total"].as_u64().expect("a total"))
}

/// The titles found by `owner` with a query, sorted.
async fn found(app: &Application, owner: &User, query: &str) -> laravel::Result<Vec<String>> {
    let (mut titles, _) = shown(app, Some(owner), &format!("/catalog{query}")).await?;
    titles.sort();
    Ok(titles)
}

#[laravel::test]
async fn each_person_finds_and_counts_only_their_datasets(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    version(&people.dataset, 1, Kind::Raster, Status::Ready, [1.0, 2.0, 3.0, 4.0]).await?;
    let decoy = Dataset::query()
        .filter(Dataset::title.eq(DECOY))
        .first()
        .await?
        .expect("the decoy");
    version(&decoy, 1, Kind::Raster, Status::Ready, [1.0, 2.0, 3.0, 4.0]).await?;

    let filters = [
        "",
        "?q=depth",
        "?kind=raster",
        "?bbox=0,0,10,10",
        "?q=depth&bbox=0,0,10,10&kind=raster",
    ];
    for filter in filters {
        for person in [&people.owner, &people.colleague] {
            let expected = (vec!["Snow depth".to_owned()], 1);
            assert_eq!(
                shown(&app, Some(person), &format!("/catalog{filter}")).await?,
                expected,
                "{filter}"
            );
            assert_eq!(outlined(&app, Some(person), filter).await, expected, "{filter}");
        }
        for (who, person) in &people.refused {
            let nothing = (Vec::new(), 0);
            assert_eq!(
                shown(&app, person.as_ref(), &format!("/catalog{filter}")).await?,
                nothing,
                "{who} {filter}"
            );
            assert_eq!(outlined(&app, person.as_ref(), filter).await, nothing, "{who} {filter}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn words_are_found_in_title_description_and_keywords(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    named(&owner, "Glacier extent", "Outlines of ice.", "cryosphere").await?;
    named(&owner, "Soil types", "Samples from the glacier foreland.", "").await?;
    named(&owner, "Rivers", "Water courses.", "glacier\nhydrology").await?;

    assert_eq!(
        found(&app, &owner, "?q=glacier").await?,
        ["Glacier extent", "Rivers", "Soil types"]
    );
    assert_eq!(found(&app, &owner, "?q=CRYOSPHERE").await?, ["Glacier extent"]);
    assert_eq!(found(&app, &owner, "?q=%22water+courses%22").await?, ["Rivers"]);
    assert_eq!(
        found(&app, &owner, "?q=%22courses+water%22").await?,
        Vec::<String>::new()
    );
    assert_eq!(
        found(&app, &owner, "?q=glacier+-water").await?,
        ["Glacier extent", "Soil types"]
    );
    assert_eq!(found(&app, &owner, "?q=").await?.len(), 3);
    for odd in [
        "%27",
        "%25",
        "%3A%2A",
        "%27%3B+DROP+TABLE+datasets%3B+--",
        "%26%7C%21%28",
    ] {
        shown(&app, Some(&owner), &format!("/catalog?q={odd}")).await?;
    }
    assert_eq!(found(&app, &owner, "").await?.len(), 3);

    Ok(())
}

#[laravel::test]
async fn the_best_match_comes_first_and_without_words_the_newest(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    named(&owner, "Snow snow snow", "Snow.", "snow").await?;
    app.travel(1.minutes());
    named(&owner, "Weather", "Rain and a little snow.", "").await?;

    let (titles, _) = shown(&app, Some(&owner), "/catalog").await?;
    assert_eq!(titles, ["Weather", "Snow snow snow"]);
    let (titles, _) = shown(&app, Some(&owner), "/catalog?q=snow").await?;
    assert_eq!(titles, ["Snow snow snow", "Weather"]);

    Ok(())
}

#[laravel::test]
async fn twenty_to_a_page(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for number in 0..21 {
        named(&owner, &format!("Set {number}"), "", "").await?;
        app.travel(1.minutes());
    }

    let (titles, total) = shown(&app, Some(&owner), "/catalog").await?;
    assert_eq!((titles.len(), total), (20, 21));
    let (titles, total) = shown(&app, Some(&owner), "/catalog?page=2").await?;
    assert_eq!((titles, total), (vec!["Set 0".to_owned()], 21));

    let stranger = user().await?;
    let page = app.get("/catalog?page=2").acting_as(&stranger).await;
    page.assert_inertia()
        .equals("results.total", 0)
        .equals("results.last_page", 1);

    Ok(())
}

#[laravel::test]
async fn a_box_finds_what_it_touches(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let east = named(&owner, "East", "", "").await?;
    version(&east, 1, Kind::Vector, Status::Ready, [170.0, -5.0, 175.0, 5.0]).await?;
    let west = named(&owner, "West", "", "").await?;
    version(&west, 1, Kind::Vector, Status::Ready, [-175.0, -5.0, -170.0, 5.0]).await?;
    let point = named(&owner, "Point", "", "").await?;
    version(&point, 1, Kind::Vector, Status::Ready, [16.0, 48.0, 16.0, 48.0]).await?;
    named(&owner, "No file", "", "").await?;

    assert_eq!(found(&app, &owner, "?bbox=160,-10,-160,10").await?, ["East", "West"]);
    assert_eq!(found(&app, &owner, "?bbox=174,0,179,1").await?, ["East"]);
    assert_eq!(found(&app, &owner, "?bbox=10,40,20,50").await?, ["Point"]);
    assert_eq!(found(&app, &owner, "?bbox=-10,-10,10,10").await?, Vec::<String>::new());

    let (mut titles, total) = outlined(&app, Some(&owner), "").await;
    titles.sort();
    // The dataset without a file is counted and listed, but has no outline.
    assert_eq!(titles, ["East", "Point", "West"]);
    assert_eq!(total, 4);
    assert_eq!(found(&app, &owner, "").await?.len(), 4);

    let body = app
        .get("/catalog/outlines?bbox=10,40,20,50")
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .json();
    assert_eq!(body["features"][0]["geometry"]["type"], "Point");

    Ok(())
}

#[laravel::test]
async fn an_outline_without_an_area_is_a_line(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let line = named(&owner, "Transect", "", "").await?;
    version(&line, 1, Kind::Vector, Status::Ready, [100.0, 10.0, 100.0, 20.0]).await?;

    // As a polygon it would have no area, and a map cannot draw that.
    let body = app.get("/catalog/outlines").acting_as(&owner).await.json();
    assert_eq!(body["features"][0]["geometry"]["type"], "LineString");

    Ok(())
}

#[laravel::test]
async fn a_box_that_is_no_box_is_refused(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for wrong in [
        "bbox=1,2,3",
        "bbox=1,2,3,4,5",
        "bbox=a,b,c,d",
        "bbox=NaN,0,1,1",
        "bbox=0,0,inf,1",
        "bbox=-181,0,1,1",
        "bbox=0,0,181,1",
        "bbox=0,-91,1,1",
        "bbox=0,0,1,91",
        "bbox=0,10,1,5",
        "kind=movie",
        "from=2020-13-01",
        "from=-005000-01-01",
        "to=-009999-01-01",
        "to=2020-01-01&from=2021-01-01",
    ] {
        app.get(format!("/catalog/outlines?{wrong}"))
            .acting_as(&owner)
            .header("accept", "application/json")
            .await
            .assert_status(422);
        println!("{wrong} ok");
        app.get(format!("/catalog?{wrong}"))
            .acting_as(&owner)
            .await
            .assert_redirect_to("/catalog")
            .assert_invalid(&[wrong.split('=').next().expect("a field")]);
    }

    Ok(())
}

#[laravel::test]
async fn kind_and_outline_come_from_the_newest_ready_version(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = named(&owner, "Changed", "", "").await?;
    version(&dataset, 1, Kind::Raster, Status::Ready, [0.0, 0.0, 1.0, 1.0]).await?;
    version(&dataset, 2, Kind::Vector, Status::Ready, [20.0, 20.0, 21.0, 21.0]).await?;
    version(&dataset, 3, Kind::Raster, Status::Failed, [40.0, 40.0, 41.0, 41.0]).await?;

    assert_eq!(found(&app, &owner, "?kind=vector").await?, ["Changed"]);
    assert_eq!(found(&app, &owner, "?kind=raster").await?, Vec::<String>::new());
    assert_eq!(found(&app, &owner, "?bbox=0,0,2,2").await?, Vec::<String>::new());
    assert_eq!(found(&app, &owner, "?bbox=40,40,42,42").await?, Vec::<String>::new());
    assert_eq!(found(&app, &owner, "?bbox=19,19,22,22").await?, ["Changed"]);

    let newest = DatasetVersion::query()
        .filter(DatasetVersion::number.eq(2))
        .first_or_fail()
        .await?;
    let page = app.get("/catalog").acting_as(&owner).await;
    page.assert_inertia()
        .equals("results.data.0.kind", "vector")
        .equals("results.data.0.picture", format!("/versions/{}/picture", newest.id));

    Ok(())
}

#[laravel::test]
async fn an_outline_brings_the_start_of_the_description(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = named(&owner, "Long", &"snow ".repeat(100), "").await?;
    version(&dataset, 1, Kind::Vector, Status::Ready, [0.0, 0.0, 1.0, 1.0]).await?;

    let outlines = app.get("/catalog/outlines").acting_as(&owner).await.json();
    let excerpt = outlines["features"][0]["properties"]["excerpt"].as_str().expect("text");
    assert!(excerpt.starts_with("snow snow") && excerpt.ends_with('…') && excerpt.len() < 210);

    Ok(())
}

#[laravel::test]
async fn a_version_that_waits_for_its_release_gives_nothing(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = named(&owner, "Corrected", "", "").await?;
    grant(&dataset, &colleague, None).await?;
    version(&dataset, 1, Kind::Vector, Status::Ready, [0.0, 0.0, 1.0, 1.0]).await?;
    version(&dataset, 2, Kind::Raster, Status::Ready, [20.0, 20.0, 21.0, 21.0]).await?;
    let id = dataset.id;
    db::query!("UPDATE dataset_versions SET released_at = NULL WHERE dataset_id = {id} AND number = 2")
        .update()
        .await?;

    // Not even its owner finds it by what only the waiting version has: the catalog shows what others get.
    for person in [&owner, &colleague] {
        for filter in ["?bbox=19,19,22,22", "?kind=raster"] {
            assert_eq!(found(&app, person, filter).await?, Vec::<String>::new(), "{filter}");
        }
        assert_eq!(found(&app, person, "?bbox=0,0,2,2").await?, ["Corrected"]);
        let page = app.get("/catalog").acting_as(person).await;
        page.assert_inertia().equals("results.data.0.kind", "vector");
    }

    Ok(())
}

#[laravel::test]
async fn a_withdrawn_version_gives_only_those_who_may_edit_its_outline(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = named(&owner, "Faulty", "", "").await?;
    grant(&dataset, &colleague, None).await?;
    version(&dataset, 1, Kind::Vector, Status::Ready, [0.0, 0.0, 1.0, 1.0]).await?;
    version(&dataset, 2, Kind::Raster, Status::Ready, [20.0, 20.0, 21.0, 21.0]).await?;
    let id = dataset.id;
    db::query!("UPDATE dataset_versions SET withdrawn_at = now() WHERE dataset_id = {id} AND number = 2")
        .update()
        .await?;

    // Neither the withdrawn version nor the one before it, which may have the same fault.
    for filter in ["?bbox=19,19,22,22", "?bbox=0,0,2,2", "?kind=raster", "?kind=vector"] {
        assert_eq!(found(&app, &colleague, filter).await?, Vec::<String>::new(), "{filter}");
        assert_eq!(
            outlined(&app, Some(&colleague), filter).await,
            (Vec::new(), 0),
            "{filter}"
        );
    }
    // It is still listed and counted, without what comes from the version.
    assert_eq!(found(&app, &colleague, "").await?, ["Faulty"]);
    assert_eq!(outlined(&app, Some(&colleague), "").await, (Vec::new(), 1));
    let page = app.get("/catalog").acting_as(&colleague).await;
    page.assert_inertia().equals("results.data.0.kind", None::<()>);

    assert_eq!(found(&app, &owner, "?bbox=19,19,22,22").await?, ["Faulty"]);
    assert_eq!(found(&app, &owner, "?kind=raster").await?, ["Faulty"]);
    assert_eq!(found(&app, &owner, "?bbox=0,0,2,2").await?, Vec::<String>::new());
    assert_eq!(outlined(&app, Some(&owner), "").await, (vec!["Faulty".to_owned()], 1));
    // Its picture would not come, for its owner either.
    let page = app.get("/catalog").acting_as(&owner).await;
    page.assert_inertia()
        .equals("results.data.0.kind", "raster")
        .equals("results.data.0.picture", None::<()>);

    Ok(())
}

#[laravel::test]
async fn a_time_finds_every_dataset_that_overlaps_it(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for (title, from, to) in [
        ("Nineties", Some("1990-01-01"), Some("1999-12-31")),
        ("Since 2010", Some("2010-01-01"), None),
        ("Until 1980", None, Some("1980-12-31")),
        ("No time", None, None),
    ] {
        let id: Uuid = named(&owner, title, "", "").await?.id;
        db::query!("UPDATE datasets SET covers_from = {from}::date, covers_to = {to}::date WHERE id = {id}")
            .update()
            .await?;
    }

    assert_eq!(
        found(&app, &owner, "?from=1999-12-31&to=2000-06-01").await?,
        ["Nineties"]
    );
    assert_eq!(found(&app, &owner, "?from=2000-01-01").await?, ["Since 2010"]);
    assert_eq!(found(&app, &owner, "?to=1980-12-31").await?, ["Until 1980"]);
    assert_eq!(
        found(&app, &owner, "?from=1970-01-01&to=2030-01-01").await?,
        ["Nineties", "Since 2010", "Until 1980"]
    );
    assert_eq!(found(&app, &owner, "?from=&to=").await?.len(), 4);

    Ok(())
}

#[laravel::test]
async fn ten_thousand_datasets_are_answered_quickly(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let id = owner.id as i64;
    db::query!(
        "INSERT INTO datasets (id, owner_id, title, description, licence, created_at, updated_at)
         SELECT gen_random_uuid(), {id}, 'Survey ' || n, 'Measured in the field.', 'CC0',
                now() - n * interval '1 minute', now()
         FROM generate_series(1, 10000) AS n"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO dataset_versions
             (id, dataset_id, number, kind, status, original_key, original_name, size_bytes, footprint, released_at, created_at,
              updated_at)
         SELECT gen_random_uuid(), id, 1, 'raster', 'ready', 'k', 'n', 1,
                ST_MakeEnvelope(random() * 90, 0, 91, 1, 4326), now(), now(), now()
         FROM datasets"
    )
    .statement()
    .await?;
    db::query!("ANALYZE datasets").statement().await?;
    db::query!("ANALYZE dataset_versions").statement().await?;

    // Someone else may open none of them, but find each second one.
    db::query!("UPDATE datasets SET on_request = true WHERE right(title, 1) IN ('0', '2', '4', '6', '8')")
        .statement()
        .await?;
    let finder = user().await?;
    for (person, query) in [&owner, &finder]
        .into_iter()
        .flat_map(|person| ["", "?q=survey", "?bbox=10,0,20,1&kind=raster&q=field"].map(|query| (person, query)))
    {
        for url in [format!("/catalog{query}"), format!("/catalog/outlines{query}")] {
            // The fastest of three, so that a busy moment of the machine is not taken for a slow query.
            let mut took = std::time::Duration::MAX;
            for _ in 0..3 {
                let started = std::time::Instant::now();
                let answer = app.get(url.as_str()).acting_as(person).await;
                took = took.min(started.elapsed());
                answer.assert_ok();
            }
            println!("{url}: {took:?}");
            assert!(took.as_millis() < 300, "{url} took {took:?}");
        }
    }

    Ok(())
}
