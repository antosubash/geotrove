mod support;

use std::path::{Path, PathBuf};

use app::models::{Dataset, DatasetVersion, Grant, Kind, Status};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;
use support::{assert_hidden, dataset_of, grant, people, run, store_derived, tile_at, user, version_of};
use tempfile::TempDir;

/// The deepest zoom of the map-ready copy, and Vienna on it.
const ZOOM: u8 = 8;
const VIENNA: (f64, f64) = (16.3647, 48.2020);

/// `europe.gpkg`'s cities as the converter turns them into vector tiles.
fn cities() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let fgb = dir.path().join("places.fgb");
    let target = dir.path().join("vector.pmtiles");
    let text = |path: &Path| path.to_str().unwrap().to_owned();
    #[rustfmt::skip]
    run("ogr2ogr", &[
        "-if", "GPKG", "-f", "FlatGeobuf", "-t_srs", "EPSG:4326", "-lco", "SPATIAL_INDEX=NO",
        &text(&fgb), "../tests/data/europe.gpkg", "places",
    ]);
    #[rustfmt::skip]
    run("tippecanoe", &[
        "-q", "-z8", "-r1", "-t", &text(dir.path()), "-o", &text(&target), "-l", "places", &text(&fgb),
    ]);
    (dir, target)
}

/// A ready version of `dataset` with `file` as its map-ready copy.
async fn vector_version(app: &Application, dataset: &Dataset, file: &Path) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    let facts = json!({
        "layers": [{
            "name": "places", "geometry": "point", "fields": [],
            "source": {"crs": "EPSG:3035", "rows": 48, "columns": []},
        }],
        "minzoom": 0, "maxzoom": ZOOM, "bounds": [-25.0, 34.0, 45.0, 72.0],
    });
    update!(version {
        kind: Kind::Vector,
        meta: facts,
    })
    .await?;
    store_derived(app, &version, file).await?;

    Ok(version)
}

fn url(version: &DatasetVersion, z: u8, x: u32, y: u32) -> String {
    format!("/versions/{}/vector/{z}/{x}/{y}", version.id)
}

fn vienna(version: &DatasetVersion) -> String {
    let (x, y) = tile_at(ZOOM, VIENNA.0, VIENNA.1);
    url(version, ZOOM, x, y)
}

#[laravel::test]
async fn a_tile_is_sent_as_it_is_stored(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = cities();
    let version = vector_version(&app, &dataset_of(&owner).await?, &file).await?;
    let archive = std::fs::read(&file)?;

    let response = app.get(vienna(&version)).acting_as(&owner).await;

    response
        .assert_ok()
        .assert_header("content-type", "application/vnd.mapbox-vector-tile")
        .assert_header("content-encoding", "gzip")
        .assert_header("cache-control", "private, no-cache");
    let tile = response.bytes().to_vec();
    assert_eq!(tile[..2], [0x1f, 0x8b]);
    assert!(archive.windows(tile.len()).any(|stored| stored == tile));

    let etag = response.header("etag").expect("an etag").to_owned();
    let again = app
        .get(vienna(&version))
        .header("if-none-match", &etag)
        .acting_as(&owner)
        .await;
    assert_eq!(again.status(), 304);
    assert!(again.bytes().is_empty());
    assert_eq!(again.header("content-type"), None);

    Ok(())
}

#[laravel::test]
async fn an_empty_tile_is_empty_and_one_that_cannot_exist_is_not_found(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (_dir, file) = cities();
    let version = vector_version(&app, &dataset_of(&owner).await?, &file).await?;

    // The south Pacific, and deeper than the archive goes.
    for (z, (x, y)) in [
        (ZOOM, tile_at(ZOOM, -150.0, -40.0)),
        (9, tile_at(9, VIENNA.0, VIENNA.1)),
    ] {
        let empty = app.get(url(&version, z, x, y)).acting_as(&owner).await;
        assert_eq!(empty.status(), 204);
        assert!(empty.bytes().is_empty());
        assert_eq!(empty.header("content-encoding"), None);
        assert_eq!(empty.header("content-type"), None);
        empty.assert_header("cache-control", "private, no-cache");
    }

    for tile in ["0/1/0", "3/0/8", "31/0/0", "8/-1/0", "a/0/0"] {
        let address = format!("/versions/{}/vector/{tile}", version.id);
        assert_eq!(app.get(address).acting_as(&owner).await.status(), 404, "{tile}");
    }

    Ok(())
}

#[laravel::test]
async fn the_owner_and_colleagues_get_tiles_and_nobody_else_does(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = cities();
    let version = vector_version(&app, &people.dataset, &file).await?;

    // Asked for first, so that the archive is open when the others ask.
    let mut etag = String::new();
    for person in [&people.owner, &people.colleague] {
        let response = app.get(vienna(&version)).acting_as(person).await;
        response.assert_ok();
        etag = response.header("etag").unwrap().to_owned();
    }

    let (x, y) = tile_at(ZOOM, VIENNA.0, VIENNA.1);
    let tiles = [format!("{ZOOM}/{x}/{y}"), format!("{ZOOM}/0/0"), "0/1/0".to_owned()];
    let addresses = |id: &str| {
        tiles
            .iter()
            .map(|tile| format!("/versions/{id}/vector/{tile}"))
            .collect()
    };
    assert_hidden(&app, &people, &version.id.to_string(), &etag, addresses).await;

    Ok(())
}

#[laravel::test]
async fn a_removed_grant_stops_the_next_tile(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let (_dir, file) = cities();
    let version = vector_version(&app, &dataset, &file).await?;
    let granted = grant(&dataset, &colleague, None).await?;

    let first = app.get(vienna(&version)).acting_as(&colleague).await;
    let etag = first.header("etag").unwrap().to_owned();
    Grant::query().filter(Grant::id.eq(granted.id)).delete().await?;

    let asked = app
        .get(vienna(&version))
        .header("if-none-match", &etag)
        .acting_as(&colleague)
        .await;
    asked.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_version_that_is_not_ready_or_not_vector_has_no_tiles(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut version = version_of(&people.dataset).await?;

    // A raster, ready.
    let response = app.get(vienna(&version)).acting_as(&people.owner).await;
    response.assert_not_found();

    for status in [Status::Uploading, Status::Converting, Status::Failed] {
        update!(version { status: status }).await?;
        let response = app.get(vienna(&version)).acting_as(&people.colleague).await;
        assert_eq!(response.status(), 409);
        app.get(vienna(&version)).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn a_copy_that_could_not_be_read_is_tried_again(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (dir, file) = cities();
    let version = vector_version(&app, &dataset_of(&owner).await?, &file).await?;
    let broken = dir.path().join("broken");
    std::fs::write(&broken, "not an archive".repeat(1000))?;
    store_derived(&app, &version, &broken).await?;

    let failed = app.get(vienna(&version)).acting_as(&owner).await;
    assert_eq!(failed.status(), 500);

    store_derived(&app, &version, &file).await?;
    app.get(vienna(&version)).acting_as(&owner).await.assert_ok();

    Ok(())
}
