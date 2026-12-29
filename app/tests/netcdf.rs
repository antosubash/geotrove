//! NetCDF files: each variable and time step is a map of its own.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use app::models::{Dataset, DatasetVersion, Kind, Status, User};
use app::services::large_files::LargeFiles;
use app::services::openness;
use app::services::tiles::Tiles;
use app::services::tokens::Holder;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::{db, storage};
use serde_json::Value;
use support::assistants::token;
use support::converter::{Converter, fresh, give, send, work};
use support::mcp::call;
use support::raster::{LATITUDE, LONGITUDE, ZOOM, elevation};
use support::{dataset_of, run, tile_at, user, version_with};

const ORIGINAL: &str = "../tests/data/elevation-float32.tif";
const TIMES: [&str; 2] = ["2020-01-01T12:00:00", "2020-01-02T12:00:00"];

fn facts(steps: usize) -> Value {
    let times: Vec<_> = (0..steps)
        .map(|step| TIMES.get(step).copied().unwrap_or(TIMES[1]))
        .collect();
    json!({
        "bands": 1, "dtype": "float32", "nodata": "NaN", "alpha": false,
        "min": 150.0, "max": 1000.0, "minzoom": 9, "maxzoom": ZOOM, "bounds": [15.29, 48.22, 15.99, 48.69],
        "source": {"crs": "EPSG:4326", "bands": 1, "width": 600, "height": 360, "pixel_size": [0.00083, 0.00083]},
        "series": {
            "variables": [
                {"name": "sst", "title": "Sea surface temperature", "unit": "Celsius", "level": null,
                 "min": 150.0, "max": 1000.0, "times": times},
                {"name": "depth", "title": "Depth at 10 m", "unit": null, "level": "10 m",
                 "min": 0.0, "max": 1.0, "times": [null]},
            ],
            "left_out": ["lat_bnds"],
        },
    })
}

/// The elevation map with every value raised, so that each step can be told from the others.
fn raised(by: u32, from: &Path) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("raised.tif");
    let (low, high) = (by.to_string(), (by + 1000).to_string());
    #[rustfmt::skip]
    run("gdal_translate", &[
        "-q", "-of", "COG", "-co", "TILING_SCHEME=GoogleMapsCompatible", "-co", "COMPRESS=ZSTD",
        "-co", "OVERVIEWS=IGNORE_EXISTING", "-co", "ADD_ALPHA=NO", "-a_nodata", "nan", "-ot", "Float32",
        "-scale", "0", "1000", &low, &high,
        from.to_str().unwrap(), target.to_str().unwrap(),
    ]);
    (dir, target)
}

/// A ready NetCDF version whose two variables have their maps in the storage.
async fn netcdf_version(app: &Application, dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let mut version = version_with(app, dataset, "sea.nc", Path::new(ORIGINAL)).await?;
    update!(version { meta: facts(2) }).await?;
    let (_dir, map) = elevation();
    let (_raised, second) = raised(100, &map);
    let files = app.resolve::<LargeFiles>().await;
    for (name, file) in [
        ("raster-0-0.tif", &map),
        ("raster-0-1.tif", &second),
        ("raster-1-0.tif", &map),
    ] {
        files.store_file(&version.map_key(name), file).await?;
    }

    Ok(version)
}

fn tile(version: &DatasetVersion, query: &str) -> String {
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    format!("/versions/{}/raster/{ZOOM}/{x}/{y}{query}", version.id)
}

#[laravel::test]
async fn each_map_draws_its_own_values_and_has_its_own_tag(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let version = netcdf_version(&app, &dataset_of(&ada).await?).await?;

    let mut drawn = Vec::new();
    for query in ["", "?variable=0&step=0", "?step=1", "?variable=1"] {
        let response = app.get(tile(&version, query)).acting_as(&ada).await;
        response.assert_ok();
        let tag = response.header("etag").expect("a tag").to_owned();
        drawn.push((tag, response.bytes().to_vec()));
    }
    // What names no map is the first one.
    assert_eq!(drawn[0], drawn[1]);
    assert_ne!(drawn[1].1, drawn[2].1);
    // The same values in the range of another variable look different.
    assert_ne!(drawn[1].1, drawn[3].1);
    let mut tags: Vec<_> = drawn[1..].iter().map(|(tag, _)| tag).collect();
    tags.sort();
    tags.dedup();
    assert_eq!(tags.len(), 3);

    // The same colours and the same values, so that only the map tells them apart.
    let same = "&min=0&max=1";
    let first = app
        .get(tile(&version, &format!("?variable=0{same}")))
        .acting_as(&ada)
        .await;
    let other = app
        .get(tile(&version, &format!("?variable=1{same}")))
        .acting_as(&ada)
        .await;
    assert_ne!(first.header("etag"), other.header("etag"));

    for query in [
        "?step=2",
        "?variable=1&step=1",
        "?variable=2",
        "?step=first",
        "?variable=-1",
    ] {
        let response = app.get(tile(&version, query)).acting_as(&ada).await;
        assert_eq!(response.status(), 404, "{query}");
    }

    Ok(())
}

#[laravel::test]
async fn a_file_with_one_map_has_only_the_first(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (_dir, file) = elevation();
    let version = support::raster::raster_version(&app, &dataset_of(&ada).await?, &file).await?;

    for (query, status) in [
        ("", 200),
        ("?variable=0&step=0", 200),
        ("?step=1", 404),
        ("?variable=1", 404),
    ] {
        let response = app.get(tile(&version, query)).acting_as(&ada).await;
        assert_eq!(response.status(), status, "{query}");
    }
    let answer = app
        .get(format!("/versions/{}/values/{LONGITUDE}/{LATITUDE}", version.id))
        .acting_as(&ada)
        .await;
    assert!(answer.json().get("variable").is_none());

    Ok(())
}

#[laravel::test]
async fn a_value_never_comes_without_its_variable_time_and_unit(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let mut dataset = dataset_of(&ada).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let version = netcdf_version(&app, &dataset).await?;
    let (script, assistant) = (
        token(&ada, Holder::Script).await?.plain_text().to_owned(),
        token(&ada, Holder::Assistant).await?.plain_text().to_owned(),
    );
    let place = json!({ "longitude": LONGITUDE, "latitude": LATITUDE });
    let api = format!("/api/versions/{}/values", version.id);

    let mut values = Vec::new();
    for (step, time) in TIMES.iter().enumerate() {
        let body = json!({ "longitude": LONGITUDE, "latitude": LATITUDE, "step": step });
        let answer = app.post(&api).token(&script).json(body).await;
        answer.assert_ok();
        let answer: Value = answer.json();
        assert_eq!(answer["variable"], "sst");
        assert_eq!(answer["unit"], "Celsius");
        assert_eq!(answer["time"], *time);
        let tool = json!({ "dataset_id": dataset.id, "place": place, "step": step });
        let same = call(&app, &assistant, "read_values", tool).await;
        assert_eq!(same["structuredContent"], answer);
        let tapped = app
            .get(format!(
                "/versions/{}/values/{LONGITUDE}/{LATITUDE}?step={step}",
                version.id
            ))
            .acting_as(&ada)
            .await;
        assert_eq!(tapped.assert_ok().json(), answer);
        values.push(answer["values"][0].as_f64().expect("a value"));
    }
    assert!((values[1] - values[0] - 100.0).abs() < 0.01, "{values:?}");

    let body = json!({ "longitude": LONGITUDE, "latitude": LATITUDE, "variable": 1 });
    let answer: Value = app.post(&api).token(&script).json(body).await.json();
    assert_eq!(answer["level"], "10 m");
    assert_eq!((&answer["unit"], &answer["time"]), (&Value::Null, &Value::Null));

    let body = json!({ "longitude": LONGITUDE, "latitude": LATITUDE, "step": 2 });
    assert_eq!(app.post(&api).token(&script).json(body).await.status(), 404);
    let tool = json!({ "dataset_id": dataset.id, "place": place, "step": 2 });
    let refused = call(&app, &assistant, "read_values", tool).await;
    let said = refused["content"][0]["text"].as_str().expect("a text");
    assert!(said.contains("no such map"), "{said}");

    let picture = call(&app, &assistant, "preview_dataset", json!({ "dataset_id": dataset.id })).await;
    let said = &picture["structuredContent"];
    assert_eq!(
        (&said["variable"], &said["time"]),
        (&json!("Sea surface temperature"), &json!(TIMES[0])),
        "{picture}"
    );

    let shown = call(&app, &assistant, "get_dataset", json!({ "dataset_id": dataset.id })).await;
    let variables = &shown["structuredContent"]["version"]["file"]["variables"];
    assert_eq!(variables[0]["times"], json!(TIMES), "{shown}");
    assert_eq!(variables[1]["typical_range"], json!([0.0, 1.0]), "{shown}");

    Ok(())
}

#[laravel::test]
async fn a_hundred_steps_stay_within_the_cache(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let mut version = version_with(&app, &dataset_of(&ada).await?, "sea.nc", Path::new(ORIGINAL)).await?;
    update!(version { meta: facts(100) }).await?;
    let (_dir, map) = elevation();
    let files = app.resolve::<LargeFiles>().await;
    for step in 0..100 {
        files
            .store_file(&version.map_key(&format!("raster-0-{step}.tif")), &map)
            .await?;
    }
    // Room for a few opened maps.
    let one = {
        let tiles = Tiles::new(1 << 30);
        draw(&app, &tiles, &version, 0).await?;
        tiles.held().await.0
    };
    let tiles = Tiles::new(one * 3);
    for step in 0..100 {
        draw(&app, &tiles, &version, step).await?;
        let (bytes, maps) = tiles.held().await;
        assert!(
            bytes <= one * 3 && maps <= 3,
            "{maps} maps of {bytes} bytes at step {step}"
        );
    }

    Ok(())
}

async fn draw(app: &Application, tiles: &Tiles, version: &DatasetVersion, step: usize) -> laravel::Result<()> {
    use app::models::Meta;
    use app::models::meta::MapAt;
    use app::services::tiles::{MapFile, Place};

    let Meta::Raster(meta) = Meta::of(version)? else {
        panic!("a raster");
    };
    let map = MapFile::of(version, &meta, MapAt { variable: 0, step }).expect("a map");
    let files = app.resolve::<LargeFiles>().await;
    let place = Place {
        longitude: LONGITUDE,
        latitude: LATITUDE,
    };
    assert!(tiles.values(files, &map, place).await?.is_some());

    Ok(())
}

/// The owner reads this before others get the file, which holds more than its maps.
#[laravel::test]
async fn what_opens_to_others_names_every_variable(app: Application) -> laravel::Result<()> {
    let version = netcdf_version(&app, &dataset_of(&user().await?).await?).await?;

    let listed = serde_json::to_value(openness::contents(&version).await?)?;
    assert_eq!(listed["variables"], json!(["sst", "depth", "lat_bnds"]));

    Ok(())
}

#[laravel::test]
async fn a_map_program_is_told_which_map_it_shows(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = dataset_of(&ada).await?;
    netcdf_version(&app, &dataset).await?;
    let script = token(&ada, Holder::Script).await?.plain_text().to_owned();

    let description = app
        .get(format!("/api/datasets/{}/wmts", dataset.id))
        .token(&script)
        .await;
    description.assert_ok();
    let title = format!(
        "<ows:Title>{} (Sea surface temperature, {})</ows:Title>",
        dataset.title, TIMES[0]
    );
    assert!(description.text().contains(&title), "{}", description.text());

    Ok(())
}

#[laravel::test]
async fn each_variable_has_a_style_of_its_own(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = dataset_of(&ada).await?;
    let version = netcdf_version(&app, &dataset).await?;
    let url = format!("/versions/{}/style", version.id);
    let ramp = |name: &str, level: Option<&str>, name_of_ramp: &str| json!({ "variable": name, "level": level, "style": { "type": "ramp", "min": 1.0, "max": 2.0, "ramp": name_of_ramp } });
    let save = async |variables: Value| {
        let body = json!({ "type": "series", "variables": variables });
        app.put(&url).acting_as(&ada).json(body).await
    };

    save(json!([ramp("depth", Some("10 m"), "grey")]))
        .await
        .assert_valid(&[]);
    // What is not named looks as it did: the first map keeps its own colours.
    let script = token(&ada, Holder::Script).await?.plain_text().to_owned();
    let wmts = format!("/api/datasets/{}/wmts", dataset.id);
    let description = app.get(&wmts).token(&script).await.text();
    assert!(!description.contains("ramp="), "{description}");

    save(json!([ramp("sst", None, "magma"), ramp("depth", Some("10 m"), "grey")]))
        .await
        .assert_valid(&[]);
    let description = app.get(&wmts).token(&script).await.text();
    assert!(description.contains("ramp=magma"), "{description}");

    for wrong in [
        ramp("salt", None, "grey"),
        ramp("depth", None, "grey"),
        ramp("depth", Some("20 m"), "grey"),
    ] {
        save(json!([wrong])).await.assert_invalid(&["style"]);
    }
    // The refusal names the variable, which need not be the one on the screen.
    let backwards =
        json!({ "variable": "depth", "level": "10 m", "style": { "type": "ramp", "min": 2.0, "max": 1.0 } });
    let refused = save(json!([backwards])).await;
    assert!(refused.text().contains("Depth at 10 m:"), "{}", refused.text());

    let twice = json!([ramp("sst", None, "grey"), ramp("sst", None, "magma")]);
    save(twice).await.assert_invalid(&["style"]);

    Ok(())
}

/// What the converter writes: the names of the maps to make, and the facts.
fn convert(folder: &Path, made: &[&str]) -> bool {
    for name in made {
        fs::write(folder.join("work").join(name), format!("map {name}")).unwrap();
    }
    give(folder, &json!({"ok": true, "meta": facts(2)}))
}

const MAPS: [&str; 3] = ["raster-0-0.tif", "raster-0-1.tif", "raster-1-0.tif"];

async fn uploaded(app: &Application, owner: &User) -> laravel::Result<DatasetVersion> {
    let mut version = version_with(app, &dataset_of(owner).await?, "sea.NC", Path::new(ORIGINAL)).await?;
    update!(version {
        kind: Kind::Raster,
        status: Status::Converting,
        released_at: None,
    })
    .await?;
    Ok(version)
}

#[laravel::test]
async fn a_version_is_ready_with_all_its_maps_stored_and_counted() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        assert!(folder.join("source/source.nc").is_file());
        let job = fs::read_to_string(folder.join("job.json")).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&job).unwrap(),
            json!({ "kind": "raster", "format": "netcdf" })
        );
        convert(folder, &MAPS)
    });
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!((version.status, &version.failure_reason), (Status::Ready, &None));
        let disk = storage::disk("s3")?;
        for name in MAPS {
            assert!(disk.exists(&version.map_key(name)).await?, "{name}");
        }
        let id = version.id;
        let counted = db::query!("SELECT derived_bytes FROM dataset_versions WHERE id = {id}")
            .scalar::<i64>()
            .await?;
        let bytes: usize = MAPS.iter().map(|name| format!("map {name}").len()).sum();
        assert_eq!(counted, Some(bytes as i64));
        // The backup names each map from this.
        assert_eq!(version.meta.as_ref().map(|meta| &meta["maps"]), Some(&json!([2, 1])));
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_conversion_with_a_missing_map_stores_nothing() -> laravel::Result<()> {
    let converter = Converter::start(|folder| convert(folder, &MAPS[..2]));
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        // As if an earlier attempt had stopped after its first map.
        let (_dir, map) = elevation();
        let files = app.resolve::<LargeFiles>().await;
        files.store_file(&version.map_key(MAPS[0]), &map).await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!(version.status, Status::Failed);
        for name in MAPS {
            assert!(!storage::disk("s3")?.exists(&version.map_key(name)).await?, "{name}");
        }
        converter.assert_clean().await
    })
    .await
}
