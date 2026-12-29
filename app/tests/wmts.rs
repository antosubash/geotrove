//! WMTS: programs such as QGIS draw a raster with the style that the dataset page shows.
mod support;

use std::num::NonZeroU32;
use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;

use app::models::{AccessLog, Action, AgreedAccess, Dataset, DatasetVersion, User, VersionStyle};
use app::services::tokens::{self, Holder};
use app::settings;
use geotrove_tiles::HALF_WORLD;
use laravel::axum;
use laravel::feature;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;
use support::assistants::token;
use support::raster::{LATITUDE, LONGITUDE, MIN, ZOOM, elevation, raster_version};
use support::{dataset_of, grant, tile_at, user};
use tokio::net::TcpListener;
use tokio::process::Command;

/// Where the GDAL test serves the app. The description names the address of the app, so it is set before the start.
fn served() -> String {
    static PORT: OnceLock<u16> = OnceLock::new();
    let port = *PORT.get_or_init(|| {
        let free = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        free.local_addr().expect("an address").port()
    });
    format!("127.0.0.1:{port}")
}

fn at_an_address() -> Application {
    app::testing::configure()
        .with_env("APP_URL", format!("http://{}", served()))
        .create()
}

async fn secret(user: &User) -> laravel::Result<String> {
    Ok(token(user, Holder::Script).await?.plain_text().to_owned())
}

/// A raster that its owner has coloured, and the files that must live as long as it.
async fn coloured(app: &Application, owner: &User) -> laravel::Result<(Dataset, DatasetVersion, tempfile::TempDir)> {
    let (dir, file) = elevation();
    let dataset = dataset_of(owner).await?;
    let version = raster_version(app, &dataset, &file).await?;
    style(
        &version,
        json!({ "type": "ramp", "min": MIN, "max": MIN + 100.0, "ramp": "magma" }),
    )
    .await?;

    Ok((dataset, version, dir))
}

async fn style(version: &DatasetVersion, style: serde_json::Value) -> laravel::Result<()> {
    VersionStyle::upsert(
        [laravel::model::row!(VersionStyle {
            version_id: version.id,
            style: style,
        })],
        [VersionStyle::version_id],
        (VersionStyle::style,),
    )
    .await?;
    Ok(())
}

fn wmts(dataset: &Dataset) -> String {
    format!("/api/datasets/{}/wmts", dataset.id)
}

fn tile(version: &DatasetVersion) -> String {
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    format!("/api/versions/{}/raster/{ZOOM}/{x}/{y}", version.id)
}

async fn description(app: &Application, secret: &str, dataset: &Dataset) -> String {
    let response = app.get(wmts(dataset)).token(secret).await;
    response.assert_ok();
    response.assert_header("content-type", "application/xml");
    String::from_utf8(response.bytes().to_vec()).expect("text")
}

#[laravel::test]
async fn a_hidden_value_of_the_saved_style_is_hidden_for_map_programs_too(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (dir, file) = elevation();
    let dataset = dataset_of(&owner).await?;
    let version = raster_version(&app, &dataset, &file).await?;
    style(
        &version,
        json!({ "type": "ramp", "min": MIN, "max": MIN + 100.0, "ramp": "magma", "hidden": -128.0 }),
    )
    .await?;

    let text = description(&app, &secret(&owner).await?, &dataset).await;

    assert!(text.contains("&amp;ramp=magma&amp;hidden=-128"), "{text}");
    drop(dir);
    Ok(())
}

#[laravel::test]
async fn the_description_names_one_layer_drawn_with_the_saved_style(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (dataset, version, _dir) = coloured(&app, &owner).await?;
    let secret = secret(&owner).await?;

    let text = description(&app, &secret, &dataset).await;
    let address = format!(
        "/api/versions/{}/raster/{{TileMatrix}}/{{TileCol}}/{{TileRow}}?min={MIN}&amp;max={}&amp;ramp=magma",
        version.id,
        MIN + 100.0
    );
    assert!(text.contains(&address), "{text}");
    assert_eq!(text.matches("<Layer>").count(), 1);
    assert!(
        text.contains("<ows:LowerCorner>15.29 48.22</ows:LowerCorner>"),
        "{text}"
    );

    // The next reading shows a changed style.
    style(
        &version,
        json!({ "type": "classes", "classes": [{ "value": 250.0, "colour": "#ff0000" }] }),
    )
    .await?;
    let text = description(&app, &secret, &dataset).await;
    assert!(text.contains("?classes=250:ff0000\""), "{text}");

    Ok(())
}

#[laravel::test]
async fn a_title_with_signs_gives_valid_xml(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (mut dataset, _version, _dir) = coloured(&app, &owner).await?;
    let title = "Heights <\"A\" & 'B'>\u{1}";
    update!(dataset { title: title }).await?;

    let text = description(&app, &secret(&owner).await?, &dataset).await;

    let mut reader = quick_xml::Reader::from_str(&text);
    reader.config_mut().check_end_names = true;
    let mut titles = Vec::new();
    loop {
        match reader.read_event().expect("well formed") {
            quick_xml::events::Event::Start(start) if start.name().as_ref() == "ows:Title" => {
                let inside = reader.read_text(start.name()).expect("a title");
                titles.push(quick_xml::escape::unescape(&inside).expect("text").into_owned());
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    // XML cannot hold a control character at all.
    assert!(titles.contains(&"Heights <\"A\" & 'B'>".to_owned()), "{titles:?}");

    Ok(())
}

/// GDAL's WMTS driver, which QGIS uses too, reads the tile at `ZOOM` through the description.
async fn read_with_gdal(url: &str, secret: Option<&str>, to: &Path) {
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    let size = 2.0 * HALF_WORLD / f64::from(1u32 << ZOOM);
    let left = -HALF_WORLD + f64::from(x) * size;
    let top = HALF_WORLD - f64::from(y) * size;
    let mut gdal = Command::new("gdal_translate");
    gdal.args([
        "-q", "-of", "ENVI", "-r", "nearest", "-outsize", "256", "256", "-projwin",
    ])
    .args([left, top, left + size, top - size].map(|edge| edge.to_string()))
    .arg(format!("WMTS:{url}"))
    .arg(to)
    .env("GDAL_DEFAULT_WMS_CACHE_PATH", to.with_extension("cache"))
    .env("NO_PROXY", "127.0.0.1")
    .env("no_proxy", "127.0.0.1")
    .stderr(Stdio::piped());
    if let Some(secret) = secret {
        gdal.env("GDAL_HTTP_HEADERS", format!("Authorization: Bearer {secret}"));
    }
    let done = gdal.output().await.expect("gdal_translate runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}

/// The bytes of each band of a PNG.
async fn bands(png: &[u8], dir: &Path) -> Vec<u8> {
    let (from, to) = (dir.join("page.png"), dir.join("page.envi"));
    tokio::fs::write(&from, png).await.expect("written");
    let done = Command::new("gdal_translate")
        .args(["-q", "-of", "ENVI"])
        .args([&from, &to])
        .output()
        .await
        .expect("gdal_translate runs");
    assert!(done.status.success());
    tokio::fs::read(to).await.expect("read")
}

#[laravel::test(app = at_an_address)]
async fn gdal_reads_the_colours_of_the_page_with_a_token_and_as_a_guest(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (mut dataset, version, dir) = coloured(&app, &owner).await?;
    let secret = secret(&owner).await?;
    let listener = TcpListener::bind(served()).await?;
    let server = format!("http://{}", served());
    let router = app.clone().into_router();
    tokio::spawn(async move { axum::serve(listener, router).await });

    let page = app
        .get(format!(
            "{}?min={MIN}&max={}&ramp=magma",
            tile(&version).trim_start_matches("/api"),
            MIN + 100.0
        ))
        .acting_as(&owner)
        .await;
    page.assert_ok();
    let shown = bands(page.bytes(), dir.path()).await;

    let url = format!("{server}{}", wmts(&dataset));
    let private = dir.path().join("private.envi");
    read_with_gdal(&url, Some(&secret), &private).await;
    assert!(tokio::fs::read(&private).await? == shown, "other colours with a token");

    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    let public = dir.path().join("public.envi");
    read_with_gdal(&url, None, &public).await;
    assert!(tokio::fs::read(&public).await? == shown, "other colours as a guest");

    Ok(())
}

#[laravel::test]
async fn an_ended_token_a_withdrawn_version_and_a_hidden_dataset_get_no_map(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (dataset, mut version, _dir) = coloured(&app, &owner).await?;
    let (viewer, stranger) = (user().await?, user().await?);
    grant(&dataset, &viewer, None).await?;
    let (seeing, other) = (secret(&viewer).await?, secret(&stranger).await?);

    // Hidden reads as missing.
    let missing = format!("/api/datasets/{}/wmts", laravel::str::uuid7());
    for url in [wmts(&dataset), tile(&version)] {
        let hidden = app.get(url).token(&other).await;
        hidden.assert_not_found();
        let none = app.get(missing.clone()).token(&other).await;
        assert_eq!(hidden.bytes(), none.bytes());
    }

    app.get(wmts(&dataset)).token(&seeing).await.assert_ok();
    update!(version {
        withdrawn_at: Some::<laravel::time::Timestamp>(laravel::now().into())
    })
    .await?;
    app.get(wmts(&dataset)).token(&seeing).await.assert_not_found();
    app.get(tile(&version)).token(&seeing).await.assert_status(410);

    let ended = tokens::issue(&viewer, "test", Holder::Script, true, -1).await?;
    let secret = ended.plain_text().to_owned();
    app.get(wmts(&dataset)).token(&secret).await.assert_status(401);
    app.get(tile(&version)).token(&secret).await.assert_status(401);

    Ok(())
}

#[laravel::test]
async fn a_vector_file_has_no_map_description_but_has_tiles(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let (_dir, file) = support::vector::cities();
    let version = support::vector::vector_version(&app, &dataset, &file).await?;
    let secret = secret(&owner).await?;

    app.get(wmts(&dataset)).token(&secret).await.assert_not_found();
    // A program that draws the tiles has to stop at the last level, or the map goes blank beyond it.
    let shown: serde_json::Value = app
        .get(format!("/api/datasets/{}", dataset.id))
        .token(&secret)
        .await
        .json();
    assert_eq!(shown["version"]["min_zoom"], 0);
    assert_eq!(shown["version"]["max_zoom"], support::vector::ZOOM);
    let (x, y) = tile_at(3, 10.0, 50.0);
    let response = app
        .get(format!("/api/versions/{}/vector/3/{x}/{y}", version.id))
        .token(&secret)
        .await;
    response.assert_ok();
    response.assert_header("content-type", "application/vnd.mapbox-vector-tile");

    Ok(())
}

#[laravel::test]
async fn a_token_that_does_not_work_takes_nothing_from_the_maps_of_the_website(
    app: Application,
) -> laravel::Result<()> {
    let owner = user().await?;
    let (mut dataset, version, _dir) = coloured(&app, &owner).await?;
    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    feature::activate_with(settings::guest_tiles, NonZeroU32::new(1).expect("one")).await?;

    // One attempt a second would come back while a slow machine makes them.
    app.freeze_time();
    for _ in 0..60 {
        app.get(tile(&version)).token("wrong").await.assert_status(401);
    }
    // Guessing is still counted, as in the rest of the API.
    app.get(tile(&version)).token("wrong").await.assert_status(429);
    app.get(tile(&version)).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn what_a_person_reads_is_logged_once_an_hour(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (dataset, version, _dir) = coloured(&app, &owner).await?;
    let viewer = user().await?;
    grant(&dataset, &viewer, None).await?;
    let secret = secret(&viewer).await?;

    for url in [tile(&version), tile(&version), wmts(&dataset), wmts(&dataset)] {
        app.get(url).token(&secret).await.assert_ok();
    }

    let opened = AccessLog::query()
        .filter(AccessLog::dataset_id.eq(dataset.id) & AccessLog::action.eq(Action::Open))
        .count()
        .await?;
    assert_eq!(opened, 1);

    Ok(())
}

#[laravel::test]
async fn tiles_have_limits_of_their_own(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (mut dataset, version, _dir) = coloured(&app, &owner).await?;
    let secret = secret(&owner).await?;

    // More than the API allows a guest in a minute.
    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    for _ in 0..61 {
        app.get(tile(&version)).await.assert_ok();
    }

    feature::activate_with(settings::token_tiles, NonZeroU32::new(2).expect("two")).await?;
    feature::activate_with(settings::guest_tiles, NonZeroU32::new(1).expect("one")).await?;
    for _ in 0..2 {
        app.get(tile(&version)).token(&secret).await.assert_ok();
    }
    app.get(tile(&version)).token(&secret).await.assert_status(429);
    // Another token has a count of its own.
    let second = token(&owner, Holder::Script).await?.plain_text().to_owned();
    app.get(tile(&version)).token(&second).await.assert_ok();
    // Guests are counted with the tiles of the pages.
    app.get(tile(&version).trim_start_matches("/api")).await.assert_ok();
    app.get(tile(&version)).await.assert_status(429);

    Ok(())
}
