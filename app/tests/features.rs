//! OGC API Features. `crates/features/tests` and the converter's tests compare the shapes with GDAL's, and the access
//! tests say who gets an answer.
mod support;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::process::Command;

use app::models::{AccessLog, Dataset, DatasetVersion, User};
use app::services::tokens::{self, Holder};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::{dataset_of, user, vector, version_of};

async fn cities(app: &Application, owner: &User) -> laravel::Result<(Dataset, DatasetVersion)> {
    let dataset = dataset_of(owner).await?;
    let (_folder, file) = vector::cities();
    let mut version = vector::vector_version(app, &dataset, &file).await?;
    vector::add_features(app, &mut version).await?;

    Ok((dataset, version))
}

fn features(dataset: &Dataset, rest: &str) -> String {
    format!("/api/datasets/{}/features{rest}", dataset.id)
}

/// The names and sizes of the cities, as GDAL reads them from the file.
fn expected() -> BTreeMap<String, i64> {
    let out = Command::new("ogrinfo")
        .args(["-json", "-features", "../tests/data/europe.gpkg", "places"])
        .output()
        .expect("ogrinfo is needed for these tests");
    let answer: Value = serde_json::from_slice(&out.stdout).expect("the cities as JSON");
    let cities = answer["layers"][0]["features"].as_array().expect("a list");
    named(cities, "adm0name", "pop_max")
}

fn named(features: &[Value], country: &str, people: &str) -> BTreeMap<String, i64> {
    features
        .iter()
        .map(|feature| {
            let properties = &feature["properties"];
            let name = format!("{}, {}", properties["name"], properties[country]);
            (name, properties[people].as_i64().expect("a number"))
        })
        .collect()
}

/// The address of the next page, without the host.
fn next(page: &Value) -> Option<String> {
    let links = page["links"].as_array()?;
    let href = links.iter().find(|link| link["rel"] == "next")?["href"].as_str()?;

    Some(href[href.find("/api/")?..].to_owned())
}

#[laravel::test]
async fn every_shape_comes_once_page_by_page(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = cities(&app, &ada).await?;

    let landing = app.get(features(&dataset, "")).acting_as(&ada).await;
    landing.assert_ok();
    let collections: Value = app.get(features(&dataset, "/collections")).acting_as(&ada).await.json();
    assert_eq!(collections["collections"][0]["id"], "1");
    assert_eq!(collections["collections"][0]["title"], "places");

    let mut all = Vec::new();
    let mut address = Some(features(&dataset, "/collections/1/items?limit=10"));
    while let Some(url) = address {
        let response = app.get(url).acting_as(&ada).await;
        response.assert_ok();
        let page: Value = response.json();
        let found = page["features"].as_array().expect("features");
        assert!(found.len() <= 10);
        assert_eq!(page["numberReturned"], found.len());
        all.extend(found.clone());
        address = next(&page);
    }
    let expected = expected();
    assert_eq!(all.len(), expected.len());
    assert_eq!(named(&all, "country", "people"), expected);

    Ok(())
}

#[laravel::test]
async fn a_box_and_a_row_find_their_shapes(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = cities(&app, &ada).await?;
    let get = async |rest: &str| app.get(features(&dataset, rest)).acting_as(&ada).await;

    // Around Vienna and Bratislava.
    let response = get("/collections/1/items?bbox=16,48,17.5,48.5").await;
    response.assert_ok();
    let page: Value = response.json();
    let mut names: Vec<&str> = page["features"]
        .as_array()
        .expect("features")
        .iter()
        .filter_map(|feature| feature["properties"]["name"].as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["Bratislava", "Vienna"]);

    let id = &page["features"][0]["id"];
    let response = get(&format!("/collections/1/items/{id}")).await;
    response.assert_ok();
    let one: Value = response.json();
    assert_eq!(one["id"], *id);
    assert_eq!(one["geometry"], page["features"][0]["geometry"]);
    assert_eq!(one["properties"], page["features"][0]["properties"]);
    assert_eq!(one["links"][0]["rel"], "self");

    for missing in ["0", "100000", "1.5", "one"] {
        get(&format!("/collections/1/items/{missing}")).await.assert_not_found();
    }
    for layer in ["0", "2", "01", "places"] {
        get(&format!("/collections/{layer}/items")).await.assert_not_found();
    }
    for wrong in [
        "bbox=1,2,3",
        "bbox=a,b,c,d",
        "bbox=0,5,1,4",
        "limit=0",
        "limit=x",
        "name=Vienna",
        "from=x",
    ] {
        get(&format!("/collections/1/items?{wrong}")).await.assert_status(400);
    }

    Ok(())
}

#[laravel::test]
async fn a_new_version_between_two_pages_does_not_mix_with_the_old_one(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = cities(&app, &ada).await?;
    let first: Value = app
        .get(features(&dataset, "/collections/1/items?limit=5"))
        .acting_as(&ada)
        .await
        .json();
    let next = next(&first).expect("a next page");

    let (_folder, file) = vector::cities();
    let mut newer = vector::vector_version(&app, &dataset, &file).await?;
    vector::add_features(&app, &mut newer).await?;

    app.get(&next).acting_as(&ada).await.assert_status(409);

    Ok(())
}

#[laravel::test]
async fn only_vector_files_with_their_shapes_stored_are_served(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = dataset_of(&ada).await?;
    let (_folder, file) = vector::cities();
    // Converted before the shapes were stored.
    let mut version = vector::vector_version(&app, &dataset, &file).await?;
    let items = features(&dataset, "/collections/1/items");

    let response = app.get(&items).acting_as(&ada).await;
    response.assert_not_found();
    response.assert_see("uploaded again");
    let stranger = user().await?;
    let hidden = app.get(&items).acting_as(&stranger).await;
    hidden.assert_not_found();
    hidden.assert_dont_see("uploaded again");

    vector::add_features(&app, &mut version).await?;
    app.get(&items).acting_as(&ada).await.assert_ok();
    // A withdrawn version has no features, also not for its owner.
    update!(version {
        withdrawn_at: Some(laravel::now()),
        withdrawn_reason: Some("Wrong".to_owned()),
    })
    .await?;
    app.get(&items).acting_as(&ada).await.assert_not_found();

    let other = dataset_of(&ada).await?;
    version_of(&other).await?;
    app.get(features(&other, "")).acting_as(&ada).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn reading_shapes_is_written_in_the_log_of_the_dataset(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = cities(&app, &ada).await?;
    let bob = user().await?;
    support::grant(&dataset, &bob, None).await?;

    app.get(features(&dataset, "/collections/1/items"))
        .acting_as(&bob)
        .await
        .assert_ok();

    let lines = AccessLog::query()
        .filter(AccessLog::dataset_id.eq(dataset.id))
        .get()
        .await?;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].user_id, Some(bob.id));

    Ok(())
}

/// A shape that took more memory than the process may have, when it was turned into a tree of values.
#[laravel::test]
async fn a_large_shape_is_given_whole(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = dataset_of(&ada).await?;
    let (_folder, file) = vector::cities();
    let mut version = vector::vector_version(&app, &dataset, &file).await?;
    let folder = tempfile::tempdir().unwrap();
    let line = folder.path().join("line.geojson");
    let corners: Vec<String> = (0..1_500_000)
        .map(|number| format!("[{},{}]", f64::from(number) * 1e-5, f64::from(number % 2)))
        .collect();
    std::fs::write(
        &line,
        format!(
            r#"{{"type":"FeatureCollection","features":[{{"type":"Feature","properties":{{"c0":1}},"geometry":{{"type":"LineString","coordinates":[{}]}}}}]}}"#,
            corners.join(",")
        ),
    )?;
    let sql = "SELECT geometry, 1 AS c0, 'long' AS c1, 'nowhere' AS c2, 1 AS c3 FROM line";
    vector::add_features_of(&app, &mut version, line.to_str().unwrap(), sql).await?;

    let response = app
        .get(features(&dataset, "/collections/1/items"))
        .acting_as(&ada)
        .await;
    response.assert_ok();
    let page: Value = response.json();
    let given = page["features"][0]["geometry"]["coordinates"]
        .as_array()
        .expect("a line");
    assert_eq!(given.len(), corners.len());

    Ok(())
}

/// Checks an answer against a schema of the standard, from `tests/ogc`.
fn assert_fits(schema: &str, document: &Value) {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ogc");
    let resources = std::fs::read_dir(folder)
        .expect("the schemas")
        .map(|entry| entry.expect("a file").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            let content: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            (
                format!("https://ogc.invalid/{name}"),
                jsonschema::Resource::from_contents(content),
            )
        });
    let registry = jsonschema::Registry::new()
        .extend(resources)
        .expect("addresses")
        .prepare()
        .expect("schemas");
    let options = jsonschema::options().with_registry(&registry);
    let root = json!({ "$ref": format!("https://ogc.invalid/{schema}.json") });
    let validator = options.build(&root).expect("a schema");
    let errors: Vec<_> = validator
        .iter_errors(document)
        .map(|error| format!("{}: {error}", error.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{schema}: {errors:?}\n{document:#}");
}

#[laravel::test]
async fn the_answers_follow_the_schemas_of_the_standard(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (dataset, _) = cities(&app, &ada).await?;

    for (rest, schema) in [
        ("", "landingPage"),
        ("/conformance", "confClasses"),
        ("/collections", "collections"),
        ("/collections/1", "collection"),
        ("/collections/1/items?limit=5", "featureCollectionGeoJSON"),
        ("/collections/1/items/1", "featureGeoJSON"),
    ] {
        let response = app.get(features(&dataset, rest)).acting_as(&ada).await;
        response.assert_ok();
        assert_fits(schema, &response.json());
    }

    Ok(())
}

/// As QGIS does, with a token, over the network.
#[laravel::test]
async fn gdal_reads_a_private_file_completely() -> laravel::Result<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let home = format!("http://{}", listener.local_addr()?);
    // The links in the answers name the app's own address.
    let app = app::testing::configure().with_env("APP_URL", home.clone()).create();
    let router = app.clone().into_router();
    tokio::spawn(async move {
        let service = router.into_make_service_with_connect_info::<SocketAddr>();
        laravel::axum::serve(listener, service).await
    });

    app.scope(async || {
        let ada = user().await?;
        let (dataset, _) = cities(&app, &ada).await?;
        let token = tokens::issue(&ada, "QGIS", Holder::Script, false, 30)
            .await?
            .plain_text()
            .to_owned();
        let folder = tempfile::tempdir().unwrap();
        let headers = folder.path().join("headers");
        std::fs::write(&headers, format!("Authorization: Bearer {token}\n"))?;
        let address = format!("OAPIF:{home}{}", features(&dataset, ""));
        let out = tokio::task::spawn_blocking(move || {
            Command::new("ogr2ogr")
                .args(["-f", "GeoJSON", "/vsistdout/", &address, "-oo", "PAGE_SIZE=10"])
                // The name that GDAL 3.8 has for headers, unlike the newer `GDAL_HTTP_HEADERS`.
                .env("GDAL_HTTP_HEADER_FILE", &headers)
                .output()
        })
        .await??;
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let read: Value = serde_json::from_slice(&out.stdout)?;
        let read = read["features"].as_array().expect("features");

        assert_eq!(named(read, "country", "people"), expected());
        assert_eq!(read.len(), expected().len());
        let vienna = read.iter().find(|city| city["properties"]["name"] == json!("Vienna"));
        let at = &vienna.expect("Vienna")["geometry"]["coordinates"];
        assert!((at[0].as_f64().unwrap() - vector::VIENNA.0).abs() < 0.01);

        Ok(())
    })
    .await
}
