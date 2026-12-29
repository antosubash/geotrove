//! The catalog's filters for photo collections, keywords and licences, and its orders.

mod support;

use app::models::{Dataset, DatasetKind, Kind, Status, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::{dataset_of, grant, outlined_version as version, user};

async fn named(owner: &User, title: &str, keywords: &str, licence: &str) -> laravel::Result<Dataset> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        title: title,
        keywords: keywords,
        licence: licence,
    })
    .await?;
    Ok(dataset)
}

/// The titles on the page, in its order.
async fn found(app: &Application, person: &User, query: &str) -> Vec<String> {
    let page = app.get(format!("/catalog{query}")).acting_as(person).await;
    let page = page.assert_inertia();
    page.prop("results.data")
        .and_then(Value::as_array)
        .expect("a list of results")
        .iter()
        .map(|item| item["title"].as_str().expect("a title").to_owned())
        .collect()
}

/// What the page offers to filter by.
async fn offered(app: &Application, person: Option<&User>, name: &str) -> Value {
    let request = app.get("/catalog");
    let response = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };
    response.assert_inertia().prop(name).cloned().expect("a list")
}

#[laravel::test]
async fn a_keyword_is_found_whole_and_however_it_is_written(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    named(&owner, "Ice", "Glacier\nsnow cover", "CC0 1.0").await?;
    named(&owner, "Rain", "snow", "CC0 1.0").await?;

    assert_eq!(found(&app, &owner, "?keyword=glacier").await, ["Ice"]);
    assert_eq!(found(&app, &owner, "?keyword=Snow+Cover").await, ["Ice"]);
    // Not a part of another keyword.
    assert_eq!(found(&app, &owner, "?keyword=snow").await, ["Rain"]);
    assert_eq!(found(&app, &owner, "?keyword=glac").await, Vec::<String>::new());
    assert_eq!(found(&app, &owner, "?keyword=%25").await, Vec::<String>::new());

    Ok(())
}

#[laravel::test]
async fn a_licence_is_found_exactly(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    named(&owner, "Open", "", "CC BY 4.0").await?;
    named(&owner, "Share alike", "", "CC BY-SA 4.0").await?;

    assert_eq!(found(&app, &owner, "?licence=CC+BY+4.0").await, ["Open"]);
    assert_eq!(found(&app, &owner, "?licence=CC+BY").await, Vec::<String>::new());

    Ok(())
}

#[laravel::test]
async fn a_cc_licence_is_found_however_photos_or_datasets_write_it(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    named(&owner, "Data", "", "CC BY-SA 4.0").await?;
    named(&owner, "Photos", "", "CC-BY-SA-4.0").await?;
    named(&owner, "Other", "", "CC BY 4.0").await?;

    for licence in ["CC+BY-SA+4.0", "CC-BY-SA-4.0"] {
        let query = format!("?licence={licence}&sort=title");
        assert_eq!(found(&app, &owner, &query).await, ["Data", "Photos"]);
    }

    Ok(())
}

#[laravel::test]
async fn photo_collections_are_a_type(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut photos = named(&owner, "Photos", "", "CC0 1.0").await?;
    update!(photos {
        kind: DatasetKind::Images
    })
    .await?;
    version(&photos, 1, Kind::Images, Status::Ready, [1.0, 2.0, 3.0, 4.0]).await?;
    let grid = named(&owner, "Grid", "", "CC0 1.0").await?;
    version(&grid, 1, Kind::Raster, Status::Ready, [1.0, 2.0, 3.0, 4.0]).await?;

    assert_eq!(found(&app, &owner, "?kind=images").await, ["Photos"]);

    Ok(())
}

#[laravel::test]
async fn filters_narrow_together_with_the_words_and_the_outlines(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for (title, keywords, licence, kind) in [
        ("Snow one", "alps", "CC0 1.0", Kind::Raster),
        ("Snow two", "alps", "CC BY 4.0", Kind::Raster),
        ("Snow three", "coast", "CC0 1.0", Kind::Raster),
        ("Snow four", "alps", "CC0 1.0", Kind::Vector),
        ("Rain", "alps", "CC0 1.0", Kind::Raster),
    ] {
        let dataset = named(&owner, title, keywords, licence).await?;
        version(&dataset, 1, kind, Status::Ready, [1.0, 2.0, 3.0, 4.0]).await?;
    }

    let query = "?q=snow&keyword=alps&licence=CC0+1.0&kind=raster";
    assert_eq!(found(&app, &owner, query).await, ["Snow one"]);
    let body = app
        .get(format!("/catalog/outlines{query}"))
        .acting_as(&owner)
        .await
        .json();
    assert_eq!(body["total"], 1);
    assert_eq!(body["features"][0]["properties"]["title"], "Snow one");

    Ok(())
}

#[laravel::test]
async fn the_order_can_be_chosen(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for title in ["beta snow", "Alpha", "gamma snow snow snow"] {
        named(&owner, title, "", "CC0 1.0").await?;
        app.travel(1.minutes());
    }

    let newest = ["gamma snow snow snow", "Alpha", "beta snow"];
    assert_eq!(found(&app, &owner, "").await, newest);
    assert_eq!(found(&app, &owner, "?sort=newest").await, newest);
    assert_eq!(
        found(&app, &owner, "?sort=oldest").await,
        ["beta snow", "Alpha", "gamma snow snow snow"]
    );
    // Without regard to case.
    assert_eq!(
        found(&app, &owner, "?sort=title").await,
        ["Alpha", "beta snow", "gamma snow snow snow"]
    );
    // A chosen order also holds with words.
    assert_eq!(
        found(&app, &owner, "?q=snow&sort=title").await,
        ["beta snow", "gamma snow snow snow"]
    );
    assert_eq!(
        found(&app, &owner, "?q=snow&sort=oldest").await,
        ["beta snow", "gamma snow snow snow"]
    );

    app.get("/catalog?sort=owner")
        .acting_as(&owner)
        .await
        .assert_redirect_to("/catalog")
        .assert_invalid(&["sort"]);
    let long = "a".repeat(256);
    for wrong in [
        "sort=owner".to_owned(),
        format!("keyword={long}"),
        format!("licence={long}"),
    ] {
        app.get(format!("/catalog/outlines?{wrong}"))
            .acting_as(&owner)
            .header("accept", "application/json")
            .await
            .assert_status(422);
    }

    Ok(())
}

#[laravel::test]
async fn only_what_a_person_may_find_is_offered(app: Application) -> laravel::Result<()> {
    let (owner, colleague, stranger) = (user().await?, user().await?, user().await?);
    let shared = named(&owner, "Shared", "Glacier\nalps", "CC BY 4.0").await?;
    grant(&shared, &colleague, None).await?;
    named(&owner, "Also alps", "Alps", "CC BY 4.0").await?;
    named(&owner, "Own", "secret place", "Terms of the secret project").await?;

    // Each once, whatever its case. The most used way of writing it is not promised.
    let keywords = offered(&app, Some(&owner), "keywords").await;
    let lower: Vec<_> = keywords
        .as_array()
        .expect("keywords")
        .iter()
        .map(|keyword| keyword.as_str().expect("a keyword").to_lowercase())
        .collect();
    assert_eq!(lower, ["alps", "glacier", "secret place"]);
    assert_eq!(
        offered(&app, Some(&owner), "licences").await,
        json!(["CC BY 4.0", "Terms of the secret project"])
    );

    assert_eq!(offered(&app, Some(&colleague), "licences").await, json!(["CC BY 4.0"]));
    let keywords = offered(&app, Some(&colleague), "keywords").await;
    assert_eq!(keywords.as_array().expect("keywords").len(), 2);
    for person in [Some(&stranger), None] {
        assert_eq!(offered(&app, person, "licences").await, json!([]));
        assert_eq!(offered(&app, person, "keywords").await, json!([]));
    }

    Ok(())
}
