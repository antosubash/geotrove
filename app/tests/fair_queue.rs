//! Conversions and imports of one person leave room for those of others.

mod support;

use std::fs;
use std::num::NonZeroU64;
use std::path::Path;

use app::models::{Dataset, DatasetVersion, Kind, Status, User};
use app::services::fair_queue::{self, Work};
use app::services::{deletions, lost_jobs, owners};
use app::settings;
use futures_util::future::join_all;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::{db, feature};
use support::converter::{Converter, fresh, give, work};
use support::{administrator, dataset_of, user, version_with};

const TIFF: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/data/elevation-float32.tif");

fn refuse(folder: &Path) -> bool {
    give(folder, &json!({ "ok": false, "reason": "Not a map" }))
}

fn succeed(folder: &Path) -> bool {
    fs::write(folder.join("work/raster.tif"), "a map").unwrap();
    let meta = json!({
        "bands": 1, "dtype": "float32", "nodata": "NaN", "alpha": false, "min": 1.5, "max": 9.0,
        "minzoom": 3, "maxzoom": 9, "bounds": [10.0, 45.0, 16.0, 48.0],
        "source": {"crs": "EPSG:4326", "bands": 1, "width": 6, "height": 3, "pixel_size": [1.0, 1.0]},
    });
    give(folder, &json!({ "ok": true, "meta": meta }))
}

/// Files that have just arrived, the oldest first.
async fn arrived(
    app: &Application,
    owner: &User,
    count: usize,
    status: Status,
) -> laravel::Result<Vec<DatasetVersion>> {
    let mut versions = Vec::new();
    for _ in 0..count {
        let dataset = dataset_of(owner).await?;
        let mut version = version_with(app, &dataset, "snow.tif", Path::new(TIFF)).await?;
        update!(version {
            kind: Kind::Raster,
            status: status,
            released_at: None,
        })
        .await?;
        versions.push(version);
    }

    Ok(versions)
}

/// Which of these are in the queue.
async fn queued(work: Work, versions: &[DatasetVersion]) -> laravel::Result<Vec<bool>> {
    let name = match work {
        Work::Convert => app::jobs::convert_version::NAME,
        Work::Import => app::jobs::import_zenodo::NAME,
    };
    let queued = lost_jobs::queued(name).await?;

    Ok(versions.iter().map(|version| queued.contains(&version.id)).collect())
}

async fn dataset(version: &DatasetVersion) -> laravel::Result<Dataset> {
    let id: Uuid = version.dataset_id;
    Dataset::find_or_fail(id).await
}

#[laravel::test]
async fn only_two_files_of_each_person_are_in_the_queue() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let (one, other) = (user().await?, user().await?);
        for (kind, status) in [(Work::Convert, Status::Converting), (Work::Import, Status::Importing)] {
            let many = arrived(&app, &one, 4, status).await?;
            let single = arrived(&app, &other, 1, status).await?;
            let sent = join_all((0..3).map(|_| fair_queue::send_next(kind, one.id))).await;
            assert_eq!(sent.into_iter().sum::<laravel::Result<usize>>()?, 2);
            assert_eq!(fair_queue::send_next(kind, other.id).await?, 1);
            assert_eq!(queued(kind, &many).await?, [true, true, false, false]);
            assert_eq!(queued(kind, &single).await?, [true]);
        }

        Ok(())
    })
    .await
}

#[laravel::test]
async fn the_next_file_follows_when_one_is_done_or_refused() -> laravel::Result<()> {
    for (convert, expected) in [(succeed as fn(&Path) -> bool, Status::Ready), (refuse, Status::Failed)] {
        let converter = Converter::start(convert);
        let app = converter.app();
        app.scope(async || {
            let owner = user().await?;
            let versions = arrived(&app, &owner, 5, Status::Converting).await?;
            fair_queue::send_next(Work::Convert, owner.id).await?;
            work(&app).await;
            for version in &versions {
                assert_eq!(fresh(version).await?.status, expected);
            }

            Ok::<_, laravel::Error>(())
        })
        .await?;
    }

    Ok(())
}

/// An upload that began first may end last.
#[laravel::test]
async fn whatever_waits_longest_comes_first() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let mut versions = arrived(&app, &owner, 3, Status::Converting).await?;
        app.travel(1.minutes());
        for status in [Status::Uploading, Status::Converting] {
            update!(versions[0] { status: status }).await?;
        }
        fair_queue::send_next(Work::Convert, owner.id).await?;
        assert_eq!(queued(Work::Convert, &versions).await?, [false, true, true]);

        Ok(())
    })
    .await
}

/// There is no disk space, so the jobs come back later.
#[laravel::test]
async fn a_job_that_has_to_wait_keeps_its_place() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        feature::activate_with(settings::conversion_space, NonZeroU64::new(1_000_000).unwrap()).await?;
        let owner = user().await?;
        let versions = arrived(&app, &owner, 3, Status::Converting).await?;
        let (attempt, other, bytes) = (laravel::str::uuid7(), versions[2].id, 999_999_i64);
        db::query!("INSERT INTO scratch_reservations VALUES ({attempt}, {other}, {bytes}, now())")
            .insert()
            .await?;
        fair_queue::send_next(Work::Convert, owner.id).await?;
        work(&app).await;
        assert_eq!(converter.starts(), 0);
        assert_eq!(queued(Work::Convert, &versions).await?, [true, true, false]);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn deleting_or_moving_a_dataset_lets_the_next_file_in() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let (owner, next, admin) = (user().await?, user().await?, administrator().await?);
        let versions = arrived(&app, &owner, 4, Status::Converting).await?;
        fair_queue::send_next(Work::Convert, owner.id).await?;

        deletions::delete(&dataset(&versions[0]).await?).await?;
        assert_eq!(queued(Work::Convert, &versions[1..]).await?, [true, true, false]);

        owners::hand_over(&admin, versions[1].dataset_id, &next).await?;
        assert_eq!(queued(Work::Convert, &versions[1..]).await?, [true, true, true]);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn the_clean_up_keeps_to_two_as_well() -> laravel::Result<()> {
    let converter = Converter::start(succeed);
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let versions = arrived(&app, &owner, 3, Status::Converting).await?;
        app.travel(11.minutes());
        assert_eq!(fair_queue::send_lost(Work::Convert).await?, 2);
        assert_eq!(fair_queue::send_lost(Work::Convert).await?, 0);
        assert_eq!(queued(Work::Convert, &versions).await?, [true, true, false]);

        Ok(())
    })
    .await
}
