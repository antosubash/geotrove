//! Runs the job against a stand-in for the converter.

mod support;

use std::fs;
use std::num::NonZeroU64;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::jobs::ConvertVersion;
use app::models::{Dataset, DatasetVersion, Kind, Status, User};
use app::services::deletions;
use app::services::large_files::LargeFiles;
use app::services::scratch::Scratch;
use app::settings;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{db, feature, storage};
use serde_json::Value;
use support::converter::{Converter, attempts, fresh, give, send, work};
use support::{dataset_of, user, version_with, ways_to_ask};

const TIFF: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/data/elevation-float32.tif");

fn meta() -> Value {
    json!({
        "bands": 1, "dtype": "float32", "nodata": "NaN", "alpha": false, "min": 1.5, "max": 9.0,
        "minzoom": 3, "maxzoom": 9, "bounds": [10.0, 45.0, 16.0, 48.0],
        "source": {"crs": "EPSG:4326", "bands": 1, "width": 6, "height": 3, "pixel_size": [1.0, 1.0]},
    })
}

fn succeed(folder: &Path) -> bool {
    fs::write(folder.join("work/raster.tif"), "a map").unwrap();
    give(folder, &json!({"ok": true, "meta": meta()}))
}

async fn uploaded(app: &Application, owner: &User) -> laravel::Result<DatasetVersion> {
    let mut version = version_with(app, &dataset_of(owner).await?, "snow.tif", Path::new(TIFF)).await?;
    update!(version {
        kind: Kind::Raster,
        status: Status::Converting,
        released_at: None,
    })
    .await?;
    Ok(version)
}

#[laravel::test]
async fn the_converter_is_told_the_format_of_the_file() -> laravel::Result<()> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let converter = Converter::start(move |folder| {
        let files: Vec<_> = fs::read_dir(folder.join("source"))
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        let job = fs::read_to_string(folder.join("job.json")).unwrap();
        record.lock().unwrap().push((files, job));
        give(folder, &json!({"ok": false, "reason": "Enough seen"}))
    });
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        for (name, source, format) in [
            ("countries.gpkg", "source.gpkg", None),
            ("countries.shp.ZIP", "source.zip", Some("shapefile")),
            ("rivers.json", "source.geojson", Some("geojson")),
            ("cities.csv", "source.csv", Some("csv")),
            ("cities.parquet", "source.parquet", Some("parquet")),
            ("Stations.XLSX", "source.xlsx", Some("xlsx")),
            ("stations.ods", "source.ods", Some("ods")),
        ] {
            let mut version = uploaded(&app, &owner).await?;
            update!(version {
                kind: Kind::Vector,
                original_name: name
            })
            .await?;
            send(&version).await?;
            work(&app).await;

            let (files, job) = seen.lock().unwrap().pop().expect(name);
            assert_eq!(files, [source], "{name}");
            let mut expected = json!({ "kind": "vector" });
            if let Some(format) = format {
                expected["format"] = json!(format);
            }
            // Only our own reader opens these, so only they may turn out to be tables.
            if matches!(format, Some("csv" | "parquet")) {
                expected["or_table"] = json!(true);
            }
            assert_eq!(serde_json::from_str::<Value>(&job)?, expected, "{name}");
        }
        converter.assert_clean().await
    })
    .await
}

fn unpacked_raster(folder: &Path) -> bool {
    fs::write(folder.join("work/raster.tif"), "a map").unwrap();
    let mut meta = meta();
    meta["kind"] = json!("raster");
    give(folder, &json!({"ok": true, "meta": meta}))
}

/// What a `.zip` holds is only known once the converter has opened it.
async fn uploaded_zip(app: &Application, owner: &User, name: &str) -> laravel::Result<DatasetVersion> {
    let mut version = uploaded(app, owner).await?;
    update!(version {
        kind: Kind::Vector,
        original_name: name
    })
    .await?;
    Ok(version)
}

#[laravel::test]
async fn a_zip_becomes_the_kind_of_map_that_the_converter_found_in_it() -> laravel::Result<()> {
    let converter = Converter::unpacking(5000, |folder| {
        assert!(folder.join("unpack-go").exists());
        unpacked_raster(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let version = uploaded_zip(&app, &user().await?, "Classes.ZIP").await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!((version.status, version.kind), (Status::Ready, Kind::Raster));
        assert_eq!(version.meta, Some(meta()));
        assert_eq!(version.derived_bytes, Some("a map".len() as i64));
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn only_a_zip_may_turn_out_to_be_another_kind() -> laravel::Result<()> {
    let converter = Converter::start(unpacked_raster);
    let app = converter.app();
    app.scope(async || {
        let version = uploaded_zip(&app, &user().await?, "europe.gpkg").await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!((version.status, version.kind), (Status::Failed, Kind::Vector));
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn an_archive_that_needs_more_space_than_there_is_is_not_unpacked() -> laravel::Result<()> {
    let converter = Converter::unpacking(u64::MAX, |_| panic!("there was no room"));
    let app = converter.app();
    app.scope(async || {
        let version = uploaded_zip(&app, &user().await?, "classes.zip").await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!(
            (version.status, version.failure_reason.as_deref()),
            (
                Status::Failed,
                Some("This file needs more disk space than the server has")
            )
        );
        converter.assert_clean().await
    })
    .await
}

async fn seen_by(app: &Application, owner: &User, version: &DatasetVersion) -> Value {
    let [.., open_page] = ways_to_ask(app).await;
    let request = app.get(format!("/datasets/{}", version.dataset_id)).acting_as(owner);
    let page = open_page
        .into_iter()
        .fold(request, |request, (name, value)| request.header(name, value))
        .await;
    page.json()["props"]["uploads"]["latest"].clone()
}

async fn waiting_jobs_named(name: &str) -> laravel::Result<i64> {
    let count = db::query!("SELECT count(*) FROM jobs WHERE payload::json ->> 'job' = {name}");
    Ok(count.scalar().await?.unwrap_or(0))
}

async fn waiting_jobs() -> laravel::Result<i64> {
    let count = db::query!("SELECT count(*) FROM jobs WHERE queue = 'conversions'");
    Ok(count.scalar().await?.unwrap_or(0))
}

#[laravel::test]
async fn a_conversion_makes_a_version_ready() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        assert_eq!(
            fs::read(folder.join("source/source.tif")).unwrap(),
            fs::read(TIFF).unwrap()
        );
        assert_eq!(
            fs::read_to_string(folder.join("job.json")).unwrap(),
            r#"{"kind":"raster"}"#
        );
        succeed(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!((version.status, &version.failure_reason), (Status::Ready, &None));
        assert_eq!((&version.meta, version.convert_bytes), (&Some(meta()), Some(2000)));
        assert_eq!(version.derived_bytes, Some("a map".len() as i64));
        let id = version.id;
        let footprint = db::query!("SELECT ST_AsText(footprint) FROM dataset_versions WHERE id = {id}")
            .scalar::<String>()
            .await?;
        assert_eq!(footprint.as_deref(), Some("POLYGON((10 45,10 48,16 48,16 45,10 45))"));
        let key = format!("derived/{id}/raster.tif");
        let stored = app.resolve::<LargeFiles>().await.read(&key, 0..5).await?;
        assert_eq!(stored.collect().await?.to_vec(), b"a map");
        storage::disk("s3")?.delete(&key).await?;
        converter.assert_clean().await?;

        // A job that comes too late changes nothing.
        send(&version).await?;
        work(&app).await;
        assert_eq!((fresh(&version).await?.status, converter.starts()), (Status::Ready, 1));
        // The owner is told once.
        assert_eq!(waiting_jobs_named("notices.file").await?, 1);
        Ok(())
    })
    .await
}

fn vector_meta(converter_says: Option<u64>) -> Value {
    let layer = |name: &str| {
        json!({
            "name": name, "geometry": "point", "fields": [], "too_small": 0,
            "source": {"crs": "EPSG:4326", "rows": 1, "columns": []},
        })
    };
    let mut meta = json!({
        "layers": [layer("one"), layer("two")],
        "minzoom": 0, "maxzoom": 9, "complete_from": 0, "bounds": [10.0, 45.0, 16.0, 48.0],
    });
    if let Some(tables) = converter_says {
        meta["tables"] = json!(tables);
        meta["features"] = json!(tables);
    }
    meta
}

fn table_meta() -> Value {
    json!({ "layers": [{ "name": "snow", "source": { "rows": 2, "columns": [] } }] })
}

fn give_table(folder: &Path) -> bool {
    fs::write(folder.join("work/table-0.parquet"), "rows").unwrap();
    let mut meta = table_meta();
    meta["kind"] = json!("table");
    meta["columns"] = json!(["depth", "height"]);
    give(folder, &json!({"ok": true, "meta": meta}))
}

#[laravel::test]
async fn a_table_is_stored_without_a_map() -> laravel::Result<()> {
    let converter = Converter::start(give_table);
    let app = converter.app();
    app.scope(async || {
        let mut version = uploaded_vector(&app).await?;
        update!(version {
            original_name: "Snow.CSV"
        })
        .await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!(
            (version.status, version.kind, version.failure_reason.clone()),
            (Status::Ready, Kind::Table, None)
        );
        let mut facts = table_meta();
        facts["tables"] = json!(1);
        assert_eq!(version.meta, Some(facts));
        assert_eq!(version.derived_bytes, Some("rows".len() as i64));
        // For the owner to choose from, if these are places after all.
        assert_eq!(
            version.points_from,
            Some(json!({"columns": ["depth", "height"], "chosen": null}))
        );
        let id = version.id;
        let footprint = db::query!("SELECT ST_AsText(footprint) FROM dataset_versions WHERE id = {id}")
            .scalar::<Option<String>>()
            .await?;
        assert_eq!(footprint, Some(None));
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_spreadsheet_is_stored_with_a_table_for_each_sheet() -> laravel::Result<()> {
    let sheets = || {
        let sheet = |name: &str| json!({ "name": name, "source": { "rows": 2, "columns": [] } });
        json!({ "layers": [sheet("Stations"), sheet("Readings")] })
    };
    let converter = Converter::start(move |folder| {
        fs::write(folder.join("work/table-0.parquet"), "rows").unwrap();
        fs::write(folder.join("work/table-1.parquet"), "more").unwrap();
        let mut meta = sheets();
        meta["kind"] = json!("table");
        give(folder, &json!({"ok": true, "meta": meta}))
    });
    let app = converter.app();
    app.scope(async || {
        for name in ["Stations.XLSX", "stations.ods"] {
            let mut version = uploaded_vector(&app).await?;
            update!(version { original_name: name }).await?;
            send(&version).await?;
            work(&app).await;

            let version = fresh(&version).await?;
            assert_eq!((version.status, version.kind), (Status::Ready, Kind::Table), "{name}");
            let mut facts = sheets();
            facts["tables"] = json!(2);
            assert_eq!(version.meta, Some(facts), "{name}");
            // A sheet has no columns that its owner could choose as places.
            assert_eq!(version.points_from, None, "{name}");
        }
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn only_a_text_table_may_turn_out_to_have_no_places() -> laravel::Result<()> {
    let converter = Converter::start(give_table);
    let app = converter.app();
    app.scope(async || {
        let mut version = uploaded_vector(&app).await?;
        update!(version {
            original_name: "europe.gpkg"
        })
        .await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!((version.status, version.kind), (Status::Failed, Kind::Vector));
        converter.assert_clean().await
    })
    .await
}

/// The files that the converter writes for layer `number`, besides the map.
fn layer_files(number: usize) -> [String; 3] {
    [
        format!("table-{number}.parquet"),
        format!("features-{number}.fgb"),
        format!("features-{number}.rows"),
    ]
}

fn give_vector(folder: &Path, tables: &[usize]) -> bool {
    fs::write(folder.join("work/vector.pmtiles"), "a map").unwrap();
    for name in tables.iter().flat_map(|&number| layer_files(number)) {
        fs::write(folder.join("work").join(&name), &name).unwrap();
    }
    // What the converter says about the tables is not believed.
    give(folder, &json!({"ok": true, "meta": vector_meta(Some(7))}))
}

async fn uploaded_vector(app: &Application) -> laravel::Result<DatasetVersion> {
    let mut version = uploaded(app, &user().await?).await?;
    update!(version { kind: Kind::Vector }).await?;
    Ok(version)
}

#[laravel::test]
async fn a_vector_conversion_stores_a_table_for_each_layer() -> laravel::Result<()> {
    let converter = Converter::start(|folder| give_vector(folder, &[0, 1]));
    let app = converter.app();
    app.scope(async || {
        let version = uploaded_vector(&app).await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!((version.status, &version.failure_reason), (Status::Ready, &None));
        assert_eq!(version.meta, Some(vector_meta(Some(2))));
        let files = app.resolve::<LargeFiles>().await;
        let id = version.id;
        let names: Vec<String> = (0..2).flat_map(layer_files).collect();
        for name in &names {
            let key = format!("derived/{id}/{name}");
            let stored = files.read(&key, 0..name.len() as u64).await?;
            assert_eq!(stored.collect().await?.to_vec(), name.as_bytes());
            storage::disk("s3")?.delete(&key).await?;
        }
        let bytes: usize = names.iter().map(String::len).sum();
        assert_eq!(version.derived_bytes, Some(("a map".len() + bytes) as i64));
        storage::disk("s3")?
            .delete(&format!("derived/{id}/vector.pmtiles"))
            .await?;
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_table_that_is_missing_or_a_link_ends_as_failed() -> laravel::Result<()> {
    let cases: [fn(&Path) -> bool; 3] = [
        |folder| give_vector(folder, &[0]),
        |folder| {
            let given = give_vector(folder, &[0, 1]);
            fs::remove_file(folder.join("work/features-1.rows")).unwrap();
            given
        },
        |folder| {
            symlink("/etc/passwd", folder.join("work/table-1.parquet")).unwrap();
            give_vector(folder, &[0])
        },
    ];
    for (number, case) in cases.into_iter().enumerate() {
        let converter = Converter::start(case);
        let app = converter.app();
        app.scope(async || {
            let version = uploaded_vector(&app).await?;
            send(&version).await?;
            work(&app).await;

            let version = fresh(&version).await?;
            assert_eq!(version.status, Status::Failed, "case {number}");
            assert_eq!(
                version.failure_reason.as_deref(),
                Some("This file could not be converted")
            );
            converter.assert_clean().await
        })
        .await?;
    }
    Ok(())
}

#[laravel::test]
async fn the_owner_learns_why_a_file_was_refused() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        give(
            folder,
            &json!({"ok": false, "reason": "This file has no coordinate system"}),
        )
    });
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let version = uploaded(&app, &owner).await?;
        send(&version).await?;
        work(&app).await;

        let latest = seen_by(&app, &owner, &version).await;
        assert_eq!(latest["status"], "failed");
        assert_eq!(latest["reason"], "This file has no coordinate system");
        assert_eq!((converter.starts(), waiting_jobs().await?), (1, 0));
        assert_eq!(waiting_jobs_named("notices.file").await?, 1);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn an_output_that_cannot_be_trusted_ends_as_failed() -> laravel::Result<()> {
    let cases: [fn(&Path) -> bool; 5] = [
        |folder| {
            symlink("/etc/passwd", folder.join("work/raster.tif")).unwrap();
            give(folder, &json!({"ok": true, "meta": meta()}))
        },
        |folder| {
            fs::create_dir(folder.join("work/raster.tif")).unwrap();
            give(folder, &json!({"ok": true, "meta": meta()}))
        },
        |folder| give(folder, &json!({"ok": true, "meta": meta()})),
        |folder| {
            succeed(folder);
            give(folder, &json!({"ok": true, "meta": {"bands": 1}}))
        },
        |folder| {
            succeed(folder);
            give(folder, &json!({"ok": true, "meta": {"layers": []}}))
        },
    ];
    for (number, case) in cases.into_iter().enumerate() {
        let converter = Converter::start(case);
        let app = converter.app();
        app.scope(async || {
            let version = uploaded(&app, &user().await?).await?;
            send(&version).await?;
            work(&app).await;

            let version = fresh(&version).await?;
            assert_eq!(version.status, Status::Failed, "case {number}");
            assert_eq!(
                version.failure_reason.as_deref(),
                Some("This file could not be converted")
            );
            converter.assert_clean().await
        })
        .await?;
    }
    Ok(())
}

#[laravel::test]
async fn a_conversion_that_takes_too_long_fails_once() -> laravel::Result<()> {
    let converting = Arc::new(AtomicBool::new(false));
    let seen = converting.clone();
    let converter = Converter::start(move |_| {
        seen.store(true, Ordering::Relaxed);
        false
    });
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        send(&version).await?;
        let wait = async {
            while !converting.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            app.travel(23.hours());
        };
        tokio::join!(work(&app), wait);

        let version = fresh(&version).await?;
        assert_eq!(version.status, Status::Failed);
        assert_eq!(
            version.failure_reason.as_deref(),
            Some("This file takes too long to convert")
        );
        assert_eq!(converter.starts(), 1);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn deleting_the_dataset_ends_its_conversion_and_leaves_no_file() -> laravel::Result<()> {
    let converting = Arc::new(AtomicBool::new(false));
    let seen = converting.clone();
    let converter = Converter::start(move |_| {
        seen.store(true, Ordering::Relaxed);
        false
    });
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        send(&version).await?;
        let files = app.resolve::<LargeFiles>().await;
        let delete = async {
            while !converting.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let dataset = Dataset::find_or_fail(version.dataset_id).await?;
            deletions::delete(&dataset).await?;
            // As if the worker had just been storing the map.
            files.store_file(&version.derived_key(), Path::new(TIFF)).await
        };
        let (_, deleted) = tokio::join!(work(&app), delete);
        deleted?;

        assert_eq!(files.size(&version.derived_key()).await?, None);
        assert_eq!(
            (converter.starts(), waiting_jobs_named("versions.convert").await?),
            (1, 0)
        );
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_job_starts_again_after_a_worker_was_killed() -> laravel::Result<()> {
    let hangs = Arc::new(AtomicBool::new(true));
    let first_hangs = hangs.clone();
    let converter = Converter::start(move |folder| !first_hangs.load(Ordering::Relaxed) && succeed(folder));
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        // Dropping the job in the middle is what remains of a worker that was killed.
        let job = async { app.job(ConvertVersion { version_id: version.id }).await };
        tokio::time::timeout(Duration::from_secs(3), job).await.unwrap_err();
        let [old] = attempts(converter.scratch.path()).try_into().unwrap();
        assert!(old.join("go").exists());
        // It must not count, even if it comes before the next attempt.
        give(&old, &json!({"ok": false, "reason": "late"}));
        hangs.store(false, Ordering::Relaxed);

        send(&version).await?;
        work(&app).await;
        assert_eq!(fresh(&version).await?.status, Status::Ready);
        assert_eq!(converter.starts(), 2);
        converter.assert_clean().await
    })
    .await
}

/// Runs a job up to the point where it converts, and `then`, while the job goes on.
async fn during_a_job<T>(
    app: &Application,
    converting: &AtomicBool,
    version: &DatasetVersion,
    then: impl AsyncFnOnce() -> T,
) -> T {
    let job = async {
        let ended = app.job(ConvertVersion { version_id: version.id });
        let ended = tokio::time::timeout(Duration::from_secs(10), ended).await;
        ended.expect("the job should notice").assert_succeeded();
    };
    let then = async {
        while !converting.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        then().await
    };
    tokio::join!(job, then).1
}

#[laravel::test]
async fn a_job_that_was_taken_over_stops_without_an_error() -> laravel::Result<()> {
    let converting = Arc::new(AtomicBool::new(false));
    let seen = converting.clone();
    let converter = Converter::start(move |_| {
        seen.store(true, Ordering::Relaxed);
        false
    });
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        during_a_job(&app, &converting, &version, async || {
            // The other worker is faster than this one can see `stopped`. In one step, because the converter
            // would take a folder that is half gone for a new job.
            let gone = tempfile::tempdir()?;
            fs::rename(
                converter.scratch.path().join(version.id.to_string()),
                gone.path().join("version"),
            )?;
            db::query!("DELETE FROM scratch_reservations").delete().await
        })
        .await?;

        converting.store(false, Ordering::Relaxed);
        let scratch = app.resolve::<Scratch>().await;
        during_a_job(&app, &converting, &version, async || {
            // The usual case: both see it.
            assert!(scratch.end_all(version.id).await?);
            Ok::<_, laravel::Error>(())
        })
        .await?;
        assert_eq!(fresh(&version).await?.status, Status::Converting);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_map_never_changes_once_it_is_ready() -> laravel::Result<()> {
    let (converting, goes_on) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (seen, may_go_on) = (converting.clone(), goes_on.clone());
    let converter = Converter::start(move |folder| {
        seen.store(true, Ordering::Relaxed);
        may_go_on.load(Ordering::Relaxed) && succeed(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let mut version = uploaded(&app, &user().await?).await?;
        let files = app.resolve::<LargeFiles>().await;
        let key = version.derived_key();
        let job_version = fresh(&version).await?;
        during_a_job(&app, &converting, &job_version, async || {
            // The worker that had the job before has just finished after all.
            files.store_file(&key, Path::new(TIFF)).await?;
            update!(version { status: Status::Ready }).await?;
            goes_on.store(true, Ordering::Relaxed);
            Ok::<_, laravel::Error>(())
        })
        .await?;

        assert_eq!(files.size(&key).await?, Some(fs::metadata(TIFF)?.len()));
        storage::disk("s3")?.delete(&key).await?;
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn trouble_on_the_server_is_tried_three_times() -> laravel::Result<()> {
    // It writes `stopped` without a result.
    let converter = Converter::start(|_| true);
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let version = uploaded(&app, &owner).await?;
        send(&version).await?;
        for attempts in 1..=3 {
            assert_eq!(fresh(&version).await?.status, Status::Converting);
            work(&app).await;
            assert_eq!(converter.starts(), attempts);
            db::query!("UPDATE jobs SET available_at = created_at").update().await?;
        }
        let latest = seen_by(&app, &owner, &version).await;
        // The page then says that something went wrong on the server.
        assert_eq!((&latest["status"], &latest["reason"]), (&json!("failed"), &Value::Null));
        converter.assert_clean().await
    })
    .await
}

async fn limit_space(bytes: u64) -> laravel::Result<()> {
    let bytes = NonZeroU64::new(bytes).ok_or_else(|| laravel::Error::msg("no space at all"))?;
    feature::activate_with(settings::conversion_space, bytes).await
}

/// Or each try would fetch the whole archive again, only to find that there is no room to unpack it.
#[laravel::test]
async fn a_zip_waits_for_the_space_to_unpack_it() -> laravel::Result<()> {
    let converter = Converter::unpacking(10_000, unpacked_raster);
    let size = fs::metadata(TIFF)?.len();
    let app = converter.app();
    app.scope(async || {
        limit_space(size + 12_000).await?;
        let owner = user().await?;
        let other = uploaded(&app, &owner).await?.id;
        let (attempt, bytes) = (laravel::str::uuid7(), 5_000_i64);
        db::query!("INSERT INTO scratch_reservations VALUES ({attempt}, {other}, {bytes}, now())")
            .insert()
            .await?;

        let version = uploaded_zip(&app, &owner, "classes.zip").await?;
        send(&version).await?;
        for _ in 0..3 {
            work(&app).await;
            assert_eq!(waiting_jobs().await?, 1);
            db::query!("UPDATE jobs SET available_at = created_at").update().await?;
        }
        assert_eq!(converter.starts(), 1);
        assert_eq!(
            fresh(&version).await?.failure_reason.as_deref(),
            Some("Waiting for disk space")
        );

        db::query!("DELETE FROM scratch_reservations").delete().await?;
        work(&app).await;
        assert_eq!(fresh(&version).await?.status, Status::Ready);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_job_waits_for_disk_space() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let size = fs::metadata(TIFF)?.len();
    let app = converter.app();
    app.scope(async || {
        limit_space(size + 2500).await?;
        let owner = user().await?;
        let other = uploaded(&app, &owner).await?.id;
        let (attempt, bytes) = (laravel::str::uuid7(), 1000_i64);
        db::query!("INSERT INTO scratch_reservations VALUES ({attempt}, {other}, {bytes}, now())")
            .insert()
            .await?;

        let version = uploaded(&app, &owner).await?;
        send(&version).await?;
        for _ in 0..20 {
            work(&app).await;
            assert_eq!(waiting_jobs().await?, 1);
            db::query!("UPDATE jobs SET available_at = created_at").update().await?;
        }
        let latest = seen_by(&app, &owner, &version).await;
        assert_eq!(latest["status"], "converting");
        assert_eq!(latest["reason"], "Waiting for disk space");
        // The size was only known to the first attempt. The others did not even fetch the file.
        assert_eq!(converter.starts(), 1);
        assert_eq!(attempts(converter.scratch.path()), Vec::<PathBuf>::new());

        db::query!("DELETE FROM scratch_reservations").delete().await?;
        work(&app).await;
        let version = fresh(&version).await?;
        assert_eq!((version.status, version.failure_reason), (Status::Ready, None));
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_file_that_can_never_fit_is_refused() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let size = fs::metadata(TIFF)?.len();
    let app = converter.app();
    app.scope(async || {
        limit_space(size + 1999).await?;
        let version = uploaded(&app, &user().await?).await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!(version.status, Status::Failed);
        assert_eq!(
            version.failure_reason.as_deref(),
            Some("This file needs more disk space than the server has")
        );
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_converter_that_is_away_is_waited_for() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    converter.stop.store(true, Ordering::Relaxed);
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        let sleeps = laravel::task::fake_sleep().and_travel();
        // The first run starts an attempt, the second cannot end it.
        for _ in 0..2 {
            app.job(ConvertVersion { version_id: version.id })
                .await
                .assert_released_after(1.minutes());
        }
        drop(sleeps);
        assert_eq!(fresh(&version).await?.status, Status::Converting);
        assert_eq!(attempts(converter.scratch.path()).len(), 1);
        Ok(())
    })
    .await
}

#[laravel::test]
async fn whatever_a_job_leaves_behind_is_removed() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        let made = std::process::Command::new("perl")
            .current_dir(folder.join("work"))
            .args(["-e", "for (1..20000) { mkdir 'd'; chdir 'd' }"])
            .status();
        assert!(made.unwrap().success());
        let closed = folder.join("work/closed");
        fs::create_dir_all(closed.join("inner")).unwrap();
        symlink(TIFF, closed.join("link")).unwrap();
        fs::set_permissions(&closed, std::os::unix::fs::PermissionsExt::from_mode(0o0)).unwrap();
        succeed(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let version = uploaded(&app, &user().await?).await?;
        send(&version).await?;
        work(&app).await;
        assert_eq!(fresh(&version).await?.status, Status::Ready);
        assert!(fs::exists(TIFF)?);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn the_clean_up_finds_lost_conversions() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let (lost, waiting) = (uploaded(&app, &owner).await?, uploaded(&app, &owner).await?);
        send(&waiting).await?;
        send(&lost).await?;
        let id = lost.id.to_string();
        db::query!("DELETE FROM jobs WHERE payload LIKE concat('%', {id}::text, '%')")
            .delete()
            .await?;
        // The lost job still holds its lock.
        assert!(ConvertVersion { version_id: lost.id }.dispatch().await?.is_none());

        // One attempt that nobody needs, and one that a job may still use.
        let folder = |version: &DatasetVersion| {
            let id = laravel::str::uuid7().to_string();
            converter.scratch.path().join(version.id.to_string()).join(id)
        };
        let (left, used) = (folder(&lost), folder(&waiting));
        for folder in [&left, &used] {
            fs::create_dir_all(folder.join("source"))?;
        }

        // An upload that has just ended may be about to send its job.
        app.command("conversions:clean").await.assert_successful();
        assert_eq!(waiting_jobs().await?, 1);
        assert!(!left.exists() && used.exists());

        app.travel(11.minutes());
        app.command("conversions:clean").await.assert_successful();
        assert_eq!(waiting_jobs().await?, 2);
        app.command("conversions:clean").await.assert_successful();
        assert_eq!(waiting_jobs().await?, 2);

        app.travel_back();
        work(&app).await;
        assert_eq!(fresh(&waiting).await?.status, Status::Ready);
        Ok(())
    })
    .await
}

/// The storage did not answer when the conversion failed, so what it had stored is still there.
#[laravel::test]
async fn the_clean_up_removes_the_maps_of_a_failed_conversion() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let files = app.resolve::<LargeFiles>().await;
        let owner = user().await?;
        let mut versions = Vec::new();
        for (status, hours_ago) in [
            (Status::Failed, 3),
            (Status::Failed, 0),
            (Status::Converting, 3),
            (Status::Ready, 3),
        ] {
            let mut version = uploaded(&app, &owner).await?;
            update!(version { status: status }).await?;
            let (id, then) = (version.id, Timestamp::from(laravel::now().minus(hours_ago.hours())));
            db::query!("UPDATE dataset_versions SET updated_at = {then} WHERE id = {id}")
                .update()
                .await?;
            files.store_file(&version.derived_key(), Path::new(TIFF)).await?;
            versions.push(version);
        }

        app.command("conversions:clean").await.assert_successful();

        let mut left = Vec::new();
        for version in &versions {
            let is_stored = files.size(&version.derived_key()).await?.is_some();
            let bytes = DatasetVersion::find_or_fail(version.id).await?.derived_bytes;
            left.push((is_stored, bytes));
        }
        // A worker that was taken over may still store a map a while after the failure, so a fresh one is looked at again.
        assert_eq!(left, [(false, Some(0)), (false, None), (true, None), (true, None)]);
        // The originals stay.
        assert!(files.size(&versions[0].original_key).await?.is_some());

        Ok(())
    })
    .await
}
