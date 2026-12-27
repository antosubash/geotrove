mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use app::models::{Dataset, DatasetVersion, Grant, Kind, Status};
use app::services::large_files::LargeFiles;
use geotrove_tiles::{Cog, Ramp, Style};
use laravel::axum::body::Body;
use laravel::axum::http::Request;
use laravel::model::update;
use laravel::testing::prelude::*;
use object_store::local::LocalFileSystem;
use serde_json::json;
use support::{comparable, dataset_of, grant, people, user, version_of};
use tempfile::TempDir;
use tower::ServiceExt;

/// A place inside `elevation-float32.tif`, at the deepest zoom of its map-ready copy.
const ZOOM: u8 = 11;
const LONGITUDE: f64 = 15.6;
const LATITUDE: f64 = 48.4;
/// The range that the version's facts give.
const MIN: f64 = 150.0;
const MAX: f64 = 1000.0;

fn run(program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("{program} is needed for these tests: {error}"));
    assert!(
        out.status.success(),
        "{program}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `elevation-float32.tif` as the converter turns it into raster tiles.
fn elevation() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("raster.tif");
    #[rustfmt::skip]
    run("gdal_translate", &[
        "-q", "-if", "GTiff", "-of", "COG", "-co", "TILING_SCHEME=GoogleMapsCompatible",
        "-co", "COMPRESS=ZSTD", "-co", "PREDICTOR=YES", "-co", "BIGTIFF=YES", "-co", "RESAMPLING=NEAREST",
        "-co", "OVERVIEWS=IGNORE_EXISTING", "-co", "ADD_ALPHA=NO", "-a_nodata", "nan",
        "../tests/data/elevation-float32.tif", target.to_str().unwrap(),
    ]);
    (dir, target)
}

/// The map tile that holds a point.
fn tile_at(z: u8, longitude: f64, latitude: f64) -> (u32, u32) {
    let size = f64::from(1u32 << z);
    let x = (longitude + 180.0) / 360.0 * size;
    let y = (1.0 - latitude.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * size;
    (x as u32, y as u32)
}

/// A ready version of `dataset` with `file` as its map-ready copy.
async fn raster_version(app: &Application, dataset: &Dataset, file: &Path) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    let facts = json!({
        "bands": 1, "dtype": "float32", "nodata": "NaN", "alpha": false,
        "min": MIN, "max": MAX, "minzoom": 9, "maxzoom": ZOOM, "bounds": [15.29, 48.22, 15.99, 48.69],
        "source": {"crs": "EPSG:4326", "bands": 1, "width": 600, "height": 360, "pixel_size": [0.00083, 0.00083]},
    });
    update!(version { meta: facts }).await?;
    store(app, &version, file).await?;

    Ok(version)
}

async fn store(app: &Application, version: &DatasetVersion, file: &Path) -> laravel::Result<()> {
    app.resolve::<LargeFiles>()
        .await
        .store_file(&version.derived_key(), file)
        .await
}

fn url(version: &DatasetVersion, z: u8, x: u32, y: u32) -> String {
    format!("/versions/{}/raster/{z}/{x}/{y}", version.id)
}

fn inside(version: &DatasetVersion) -> String {
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    url(version, ZOOM, x, y)
}

/// What the tile crate draws from the same file.
async fn drawn(file: &Path, min: f64, max: f64, ramp: Ramp) -> Vec<u8> {
    let store = Arc::new(LocalFileSystem::new_with_prefix(file.parent().unwrap()).unwrap());
    let cog = Cog::open(store, "raster.tif".into()).await.unwrap();
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    geotrove_tiles::tile(&cog, ZOOM, x, y, &Style { min, max, ramp })
        .await
        .unwrap()
        .expect("a tile")
}

#[laravel::test]
async fn a_tile_is_drawn_with_the_range_and_ramp_that_were_asked_for(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&owner).await?, &file).await?;

    let plain = app.get(inside(&version)).acting_as(&owner).await;
    plain
        .assert_ok()
        .assert_header("content-type", "image/png")
        .assert_header("cache-control", "private, no-cache");
    assert!(plain.bytes()[..] == drawn(&file, MIN, MAX, Ramp::Viridis).await);

    for (query, min, max, ramp) in [
        ("min=300&max=500&ramp=magma", 300.0, 500.0, Ramp::Magma),
        ("ramp=grey", MIN, MAX, Ramp::Grey),
        // What cannot be used is left out, as for any filter in an address.
        ("min=abc&max=inf&ramp=rainbow", MIN, MAX, Ramp::Viridis),
        ("min=NaN&max=", MIN, MAX, Ramp::Viridis),
    ] {
        let response = app.get(format!("{}?{query}", inside(&version))).acting_as(&owner).await;
        response.assert_ok();
        assert!(response.bytes()[..] == drawn(&file, min, max, ramp).await, "{query}");
    }

    Ok(())
}

#[laravel::test]
async fn a_tile_without_data_is_empty_and_one_that_cannot_exist_is_not_found(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&owner).await?, &file).await?;

    let empty = app.get(url(&version, ZOOM, 0, 0)).acting_as(&owner).await;
    assert_eq!(empty.status(), 204);
    assert!(empty.bytes().is_empty());
    empty.assert_header("cache-control", "private, no-cache");

    for tile in ["0/1/0", "3/0/8", "31/0/0", "256/0/0", "11/-1/0", "a/0/0", "11/0/0.png"] {
        let address = format!("/versions/{}/raster/{tile}", version.id);
        assert_eq!(app.get(address).acting_as(&owner).await.status(), 404, "{tile}");
    }

    Ok(())
}

#[laravel::test]
async fn a_tile_the_browser_already_has_is_not_sent_again(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&owner).await?, &file).await?;

    for address in [inside(&version), url(&version, ZOOM, 0, 0)] {
        let first = app.get(&address).acting_as(&owner).await;
        let etag = first.header("etag").expect("an etag").to_owned();
        assert!(etag.starts_with('"') && etag.ends_with('"'), "{etag}");

        for asked in [etag.clone(), format!("\"other\", W/{etag}"), "*".to_owned()] {
            let again = app
                .get(&address)
                .header("if-none-match", &asked)
                .acting_as(&owner)
                .await;
            assert_eq!(again.status(), 304, "{address} {asked}");
            assert!(again.bytes().is_empty());
            assert_eq!(again.header("etag"), Some(etag.as_str()));
            again.assert_header("cache-control", "private, no-cache");
        }

        let styled = app
            .get(format!("{address}?ramp=magma"))
            .header("if-none-match", &etag)
            .acting_as(&owner)
            .await;
        assert_ne!(styled.status(), 304);
        assert_ne!(styled.header("etag"), Some(etag.as_str()));
    }

    Ok(())
}

#[laravel::test]
async fn the_owner_and_colleagues_get_tiles_and_nobody_else_does(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &people.dataset, &file).await?;
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);

    // Asked for first, so that the header is cached when the others ask.
    let mut etag = String::new();
    for person in [&people.owner, &people.colleague] {
        let response = app.get(inside(&version)).acting_as(person).await;
        response.assert_ok();
        etag = response.header("etag").unwrap().to_owned();
    }

    let missing = laravel::str::uuid7().to_string();
    // Without the current version, Inertia answers 409 and asks for a fresh page.
    let page = app.get("/login").await.assert_inertia().page().version.clone();
    let kinds: [&[(&str, &str)]; 3] = [
        &[("accept", "text/html")],
        &[("accept", "application/json")],
        &[
            ("accept", "text/html"),
            ("x-inertia", "true"),
            ("x-inertia-version", page.as_str()),
        ],
    ];
    let tiles = [
        format!("{ZOOM}/{x}/{y}"),
        format!("{ZOOM}/0/0?min=abc"),
        "0/1/0".to_owned(),
    ];
    for (who, person) in &people.refused {
        for headers in kinds {
            for tile in &tiles {
                // Knowing the tag of a tile must not change the answer either.
                for tag in [None, Some(etag.as_str()), Some("*")] {
                    // The dataset that is hidden, one that does not exist, and no id at all.
                    let mut answers = Vec::new();
                    for id in [&version.id.to_string(), &missing, "not-an-id"] {
                        let mut request = app.get(format!("/versions/{id}/raster/{tile}"));
                        for (name, value) in headers {
                            request = request.header(name, value);
                        }
                        if let Some(tag) = tag {
                            request = request.header("if-none-match", tag);
                        }
                        if let Some(person) = person {
                            request = request.acting_as(person);
                        }
                        let response = request.await;
                        assert_eq!(response.status(), 404, "{who} {id} {tile}");
                        answers.push(comparable(&response, id));
                    }
                    assert!(
                        answers.iter().all(|answer| *answer == answers[0]),
                        "{who} {headers:?} {tile}"
                    );
                }
            }
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_removed_grant_stops_the_next_tile(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset, &file).await?;
    let granted = grant(&dataset, &colleague, None).await?;

    let first = app.get(inside(&version)).acting_as(&colleague).await;
    let etag = first.header("etag").unwrap().to_owned();
    Grant::query().filter(Grant::id.eq(granted.id)).delete().await?;

    let asked = app
        .get(inside(&version))
        .header("if-none-match", &etag)
        .acting_as(&colleague)
        .await;
    asked.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_version_that_is_not_ready_or_not_a_raster_has_no_tiles(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut version = version_of(&people.dataset).await?;

    for status in [Status::Uploading, Status::Converting, Status::Failed] {
        update!(version { status: status }).await?;
        let response = app.get(inside(&version)).acting_as(&people.colleague).await;
        assert_eq!(response.status(), 409);
        app.get(inside(&version)).await.assert_not_found();
    }

    update!(version {
        status: Status::Ready,
        kind: Kind::Vector,
    })
    .await?;
    let response = app.get(inside(&version)).acting_as(&people.owner).await;
    response.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_copy_that_could_not_be_read_is_tried_again(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&owner).await?, &file).await?;
    let broken = dir.path().join("broken");
    std::fs::write(&broken, "not a raster".repeat(1000))?;
    store(&app, &version, &broken).await?;

    let failed = app.get(inside(&version)).acting_as(&owner).await;
    assert_eq!(failed.status(), 500);

    store(&app, &version, &file).await?;
    app.get(inside(&version)).acting_as(&owner).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn pages_stay_fast_while_many_tiles_are_drawn(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&owner).await?, &file).await?;

    let login = app
        .post("/login")
        .form([("email", owner.email.as_str()), ("password", "password")])
        .await;
    let cookies: Vec<_> = login
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|cookie| cookie.to_str().ok()?.split(';').next())
        .collect();
    let cookies = cookies.join("; ");
    let router = app.clone().into_router();
    let request = |address: String| {
        Request::builder()
            .uri(address)
            .header("host", "localhost")
            .header("cookie", &cookies)
            .body(Body::empty())
            .unwrap()
    };

    let tiles: Vec<_> = (0..200)
        .map(|i| {
            // Each with its own range, as if 200 different tiles.
            let address = format!("{}?min={i}", inside(&version));
            tokio::spawn(router.clone().oneshot(request(address)))
        })
        .collect();

    let mut slowest = Duration::ZERO;
    while !tiles.iter().all(|tile| tile.is_finished()) {
        let started = Instant::now();
        let up = router.clone().oneshot(request("/up".to_owned())).await.unwrap();
        assert_eq!(up.status(), 200);
        slowest = slowest.max(started.elapsed());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    for tile in tiles {
        assert_eq!(tile.await.unwrap().unwrap().status(), 200);
    }
    assert!(slowest < Duration::from_millis(200), "{slowest:?}");

    Ok(())
}
