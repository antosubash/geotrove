//! The page of a dataset with its earlier versions, and the page of each version.

mod support;

use app::models::{AgreedAccess, Dataset, DatasetVersion, Kind, Status, User};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::levels::open;
use support::{People, in_days, people, version_of};

async fn props(app: &Application, person: &User, url: &str) -> Value {
    let page = app.get(url).acting_as(person).await;
    Value::Object(page.assert_inertia().component("datasets/show").page().props.clone())
}

fn url_of(dataset: &Dataset, number: i32) -> String {
    format!("/datasets/{}/versions/{number}", dataset.id)
}

async fn ask(app: &Application, person: &User, url: &str) -> TestResponse {
    app.get(url).acting_as(person).await
}

fn numbers(props: &Value) -> Vec<i64> {
    let versions = props["versions"]["all"].as_array().expect("a list");
    versions
        .iter()
        .map(|version| version["number"].as_i64().unwrap())
        .collect()
}

/// Two released versions and one that waits.
async fn three_versions(dataset: &Dataset) -> laravel::Result<[DatasetVersion; 3]> {
    let mut first = version_of(dataset).await?;
    update!(first {
        original_name: "first.tif",
        released_at: in_days(-400),
        checksum: Some("a".repeat(64)),
    })
    .await?;
    let mut second = version_of(dataset).await?;
    update!(second {
        original_name: "second.tif",
        change_note: Some("The height was in feet".to_owned()),
    })
    .await?;
    let mut third = version_of(dataset).await?;
    update!(third {
        original_name: "third.tif",
        change_note: Some("One more winter".to_owned()),
        released_at: None,
    })
    .await?;

    Ok([first, second, third])
}

#[laravel::test]
async fn the_page_opens_the_newest_version_and_lists_the_others(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let [first, second, mut third] = three_versions(dataset).await?;

    let page = props(&app, colleague, &format!("/datasets/{}", dataset.id)).await;
    assert_eq!(page["file"]["ready"]["id"], json!(second.id));
    assert_eq!(page["versions"]["shown"]["number"], 2);
    assert_eq!(page["versions"]["shown"]["change_note"], "The height was in feet");
    assert_eq!(page["versions"]["to_release"], Value::Null);
    assert_eq!(numbers(&page), [2, 1]);

    let earlier = props(&app, colleague, &url_of(dataset, 1)).await;
    assert_eq!(earlier["file"]["ready"]["id"], json!(first.id));
    assert_eq!(earlier["file"]["ready"]["name"], "first.tif");
    assert_eq!(earlier["versions"]["shown"]["checksum"], json!("a".repeat(64)));
    let address = earlier["versions"]["shown"]["address"].as_str().unwrap();
    assert!(address.starts_with("http") && address.ends_with(&url_of(dataset, 1)));
    assert_eq!(numbers(&earlier), [2, 1]);

    // Nobody else learns that a third one waits.
    ask(&app, colleague, &url_of(dataset, 3)).await.assert_not_found();
    let text = ask(&app, colleague, &format!("/datasets/{}", dataset.id)).await.text();
    assert!(!text.contains("third.tif") && !text.contains("One more winter"));

    let own = props(&app, owner, &format!("/datasets/{}", dataset.id)).await;
    assert_eq!(own["file"]["ready"]["id"], json!(second.id));
    assert_eq!(
        (numbers(&own), &own["versions"]["to_release"]),
        (vec![3, 2, 1], &Value::Null)
    );
    assert_eq!(own["versions"]["all"][0]["released_at"], Value::Null);
    assert_eq!(own["versions"]["all"][0]["name"], "third.tif");
    assert!(own["versions"]["all"][0]["size"].is_string());
    let preview = props(&app, owner, &url_of(dataset, 3)).await;
    assert_eq!(preview["file"]["ready"]["id"], json!(third.id));
    assert_eq!(preview["versions"]["to_release"]["id"], json!(third.id));

    for by_assistant in [false, true] {
        update!(third {
            needs_release: by_assistant
        })
        .await?;
        let preview = props(&app, owner, &url_of(dataset, 3)).await;
        assert_eq!(preview["versions"]["to_release"]["from_assistant"], json!(by_assistant));
    }
    Ok(())
}

#[laravel::test]
async fn an_older_version_stays_available_when_the_newest_is_withdrawn(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let [first, mut second, _] = three_versions(dataset).await?;
    update!(second {
        withdrawn_at: laravel::now(),
        withdrawn_reason: Some("Still wrong".to_owned())
    })
    .await?;

    let page = props(&app, colleague, &format!("/datasets/{}", dataset.id)).await;
    assert_eq!(
        (&page["file"]["ready"], &page["file"]["map"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(page["file"]["withdrawn"]["reason"], "Still wrong");
    assert_eq!(numbers(&page), [2, 1]);
    assert!(page["versions"]["all"][0]["withdrawn_at"].is_string());
    for hidden in ["second.tif", "in feet"] {
        assert!(!page.to_string().contains(hidden), "{hidden}");
    }
    let own = props(&app, owner, &format!("/datasets/{}", dataset.id)).await;
    assert_eq!(own["versions"]["shown"]["change_note"], "The height was in feet");

    let earlier = props(&app, colleague, &url_of(dataset, 1)).await;
    assert_eq!(earlier["file"]["ready"]["id"], json!(first.id));
    assert_eq!(earlier["file"]["withdrawn"], Value::Null);
    Ok(())
}

#[laravel::test]
async fn the_page_tells_what_the_file_holds_to_those_who_get_it(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let mut raster = version_of(dataset).await?;
    let facts = json!({
        "bands": 1, "dtype": "float32", "nodata": null, "alpha": false, "min": 1.0, "max": 2.0,
        "minzoom": 0, "maxzoom": 8, "bounds": [16.0, 48.0, 17.0, 49.0],
        "source": {"crs": "EPSG:3035", "bands": 1, "width": 400, "height": 300, "pixel_size": [25.0, 25.0]},
    });
    update!(raster { meta: facts }).await?;

    let page = props(&app, colleague, &url_of(dataset, 1)).await;
    assert!(page["file"]["ready"]["uploaded_at"].is_string());
    assert_eq!(page["file"]["ready"]["facts"]["crs"], "EPSG:3035");
    assert_eq!(page["file"]["ready"]["facts"]["width"], 400);
    assert_eq!(page["file"]["ready"]["facts"]["height"], 300);
    assert_eq!(page["file"]["ready"]["facts"]["pixel_size"], json!([25.0, 25.0]));

    let mut vector = version_of(dataset).await?;
    let facts = json!({
        "layers": [{
            "name": "places", "geometry": "point", "fields": [],
            "source": {"crs": "EPSG:4326", "rows": 48, "columns": [{"name": "people", "type": "Integer64"}]},
        }],
        "minzoom": 0, "maxzoom": 8, "bounds": [16.0, 48.0, 17.0, 49.0],
    });
    update!(vector {
        kind: Kind::Vector,
        meta: facts
    })
    .await?;

    let page = props(&app, colleague, &url_of(dataset, 2)).await;
    let layer = &page["file"]["ready"]["facts"]["layers"][0];
    assert_eq!((&layer["name"], &layer["rows"]), (&json!("places"), &json!(48)));
    assert_eq!(layer["columns"], json!([{"name": "people", "type": "Integer64"}]));

    // Column names are data of a withdrawn file, which only those who may edit still get.
    update!(vector {
        withdrawn_at: laravel::now()
    })
    .await?;
    let text = ask(&app, colleague, &url_of(dataset, 2)).await.text();
    assert!(!text.contains("Integer64"));
    let own = props(&app, owner, &url_of(dataset, 2)).await;
    assert_eq!(own["file"]["ready"]["facts"]["layers"][0]["rows"], 48);
    Ok(())
}

#[laravel::test]
async fn a_guest_gets_the_released_versions_of_a_public_dataset(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let [mut first, second, _] = three_versions(&people.dataset).await?;
    let address = |number| url_of(&people.dataset, number);
    app.get(address(2)).await.assert_not_found();
    open(&people, Some(AgreedAccess::Public), None).await?;
    update!(first {
        withdrawn_at: laravel::now()
    })
    .await?;

    let page = app.get(address(2)).await;
    let page = Value::Object(page.assert_inertia().page().props.clone());
    assert_eq!(page["file"]["ready"]["id"], json!(second.id));
    assert_eq!(
        (numbers(&page), &page["versions"]["to_release"]),
        (vec![2, 1], &Value::Null)
    );
    assert!(!page.to_string().contains("first.tif"));
    app.get(address(3)).await.assert_not_found();
    let withdrawn = app.get(address(1)).await.text();
    assert!(!withdrawn.contains("first.tif"));

    Ok(())
}

#[laravel::test]
async fn a_version_that_is_not_ready_has_no_page(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut version = version_of(&people.dataset).await?;
    for status in [Status::Importing, Status::Uploading, Status::Converting, Status::Failed] {
        update!(version {
            status: status,
            released_at: None
        })
        .await?;
        for person in [&people.owner, &people.colleague] {
            ask(&app, person, &url_of(&people.dataset, 1)).await.assert_not_found();
        }
        let page = props(&app, &people.owner, &format!("/datasets/{}", people.dataset.id)).await;
        assert_eq!((numbers(&page), &page["versions"]["shown"]), (vec![], &Value::Null));
    }
    for number in ["0", "-1", "2", "99999999999", "one"] {
        let url = format!("/datasets/{}/versions/{number}", people.dataset.id);
        ask(&app, &people.owner, &url).await.assert_not_found();
    }
    Ok(())
}
