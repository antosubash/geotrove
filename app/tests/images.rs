//! Collections of photos: how an archive becomes photos, and who may have them.

mod support;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use app::jobs::ConvertVersion;
use app::models::{
    AgreedAccess, Dataset, DatasetKind, DatasetVersion, Image, ImageState, Kind, ProjectAccess, Status, User,
};
use app::services::deletions;
use app::services::lost_jobs;
use futures_util::TryStreamExt;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use laravel::{db, storage};
use serde_json::Value;
use support::converter::{Converter, fresh, give, send, work};
use support::{dataset_of, grant, project_of, user, version_with};

const COPIES: [&str; 4] = ["original.jpg", "small.jpg", "medium.jpg", "full.jpg"];

/// A photo as the converter gives it. The stand-in only checks how files travel, so their content is their name.
fn photo(folder: &Path, number: usize, mark: char) -> Value {
    let photo = folder.join(format!("work/photos/{number}"));
    fs::create_dir_all(&photo).unwrap();
    for name in COPIES {
        fs::write(photo.join(name), format!("{mark} {name}")).unwrap();
    }
    json!({
        "name": format!("walk/{mark}.jpg"), "folder": format!("photos/{number}"),
        "checksum": mark.to_string().repeat(64), "width": 40, "height": 30,
        "taken_at": "2024-05-31T14:03:09", "position": [16.37, 48.21], "direction": 90.5,
    })
}

fn photos(folder: &Path, photos: &[Value]) -> bool {
    give(
        folder,
        &json!({"ok": true, "meta": {"photos": photos, "duplicates": 1, "skipped": 2}}),
    )
}

async fn collection(owner: &User) -> laravel::Result<Dataset> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        kind: DatasetKind::Images,
        licence: "CC-BY-4.0"
    })
    .await?;
    Ok(dataset)
}

async fn uploaded(app: &Application, dataset: &Dataset, number: i32) -> laravel::Result<DatasetVersion> {
    let file = tempfile::NamedTempFile::new()?;
    fs::write(file.path(), "an archive")?;
    // The helper takes the next number, which may be the one that is wanted.
    let id = dataset.id;
    db::query!("UPDATE dataset_versions SET number = number + 100 WHERE dataset_id = {id}")
        .update()
        .await?;
    let mut version = version_with(app, dataset, "walk.zip", file.path()).await?;
    update!(version {
        kind: Kind::Images,
        number: number,
        status: Status::Converting,
        released_at: None,
    })
    .await?;
    Ok(version)
}

async fn images(dataset: &Dataset) -> laravel::Result<Vec<Image>> {
    Image::query()
        .filter(Image::dataset_id.eq(dataset.id))
        .order_by(Image::name.asc())
        .get()
        .await
}

async fn stored(image: &Image) -> laravel::Result<BTreeSet<String>> {
    storage::disk("s3")?
        .all_files(&Image::folder(image.version_id, image.id))
        .try_collect()
        .await
}

async fn has_archive(version: &DatasetVersion) -> laravel::Result<bool> {
    storage::disk("s3")?.exists(&version.original_key).await
}

#[laravel::test]
async fn an_archive_becomes_photos_and_is_deleted() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        assert_eq!(fs::read(folder.join("source/source.zip")).unwrap(), b"an archive");
        assert_eq!(
            fs::read_to_string(folder.join("job.json")).unwrap(),
            r#"{"kind":"images"}"#
        );
        let mut plain = photo(folder, 1, 'b');
        plain["taken_at"] = json!("2024-13-45T99:00:00");
        plain["position"] = Value::Null;
        plain["direction"] = Value::Null;
        let large = json!({"name": "c.jpg", "folder": null, "checksum": null, "reason": "Too large"});
        photos(folder, &[photo(folder, 0, 'a'), plain, large])
    });
    let app = converter.app();
    app.scope(async || {
        let dataset = collection(&user().await?).await?;
        let version = uploaded(&app, &dataset, 1).await?;
        send(&version).await?;
        work(&app).await;

        let version = fresh(&version).await?;
        assert_eq!((version.status, &version.failure_reason), (Status::Ready, &None));
        let emails = db::query!("SELECT count(*) FROM jobs WHERE payload::json ->> 'job' = 'notices.file'");
        assert_eq!(emails.scalar::<i64>().await?, Some(1));
        assert!(version.released_at.is_some());
        assert_eq!(version.meta, Some(json!({"photos": 3, "duplicates": 1, "skipped": 2})));
        assert!(version.original_deleted_at.is_some());
        assert!(!has_archive(&version).await?);

        let rows = images(&dataset).await?;
        let [large, full, plain] = rows.as_slice() else {
            panic!("three photos, not {}", rows.len());
        };
        assert_eq!((full.name.as_str(), full.state), ("walk/a.jpg", ImageState::Waiting));
        assert_eq!(full.taken_at, Some(date(2024, 5, 31).at(14, 3, 9, 0)));
        assert_eq!(
            (full.direction, full.licence.as_deref()),
            (Some(90.5), Some("CC-BY-4.0"))
        );
        let id = full.id;
        let place = db::query!("SELECT ST_AsText(position) FROM images WHERE id = {id}")
            .scalar::<String>()
            .await?;
        assert_eq!(place.as_deref(), Some("POINT(16.37 48.21)"));
        assert_eq!((plain.taken_at, plain.direction), (None, None));
        let without_place = db::query!("SELECT count(*) FROM images WHERE position IS NULL")
            .scalar::<i64>()
            .await?;
        assert_eq!(without_place, Some(2));
        assert_eq!(
            (large.state, large.failure_reason.as_deref(), &large.original_key),
            (ImageState::Failed, Some("Too large"), &None)
        );

        let run = full.current_run_id.unwrap();
        let folder = Image::folder(version.id, full.id);
        let expected = ["full.jpg", "medium.jpg", "small.jpg"].map(|name| format!("{folder}/{run}/{name}"));
        let mut expected = BTreeSet::from(expected);
        expected.insert(format!("{folder}/original.jpg"));
        assert_eq!(stored(full).await?, expected);
        let small = storage::disk("s3")?.get(&format!("{folder}/{run}/small.jpg")).await?;
        assert_eq!(small, b"a small.jpg".as_slice());
        let mut bytes = 0;
        for key in stored(full).await?.union(&stored(plain).await?) {
            bytes += storage::disk("s3")?.get(key).await?.len();
        }
        assert_eq!(version.derived_bytes, Some(bytes as i64));
        let runs = db::query!("SELECT count(*) FROM image_runs WHERE image_id = {id}")
            .scalar::<i64>()
            .await?;
        assert_eq!(runs, Some(1));
        // Their faces and number plates are covered next.
        assert!(lost_jobs::queued("photos.cover").await?.contains(&version.id));
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_photo_that_the_collection_has_already_is_not_added_twice() -> laravel::Result<()> {
    let converter = Converter::start(|folder| photos(folder, &[photo(folder, 0, 'a')]));
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let (dataset, other) = (collection(&owner).await?, collection(&owner).await?);
        for (dataset, new) in [(&dataset, 1), (&dataset, 0), (&other, 1)] {
            let version = uploaded(&app, dataset, 1).await?;
            send(&version).await?;
            work(&app).await;
            let version = fresh(&version).await?;
            let expected = json!({"photos": new, "duplicates": 2 - new, "skipped": 2});
            assert_eq!((version.status, version.meta), (Status::Ready, Some(expected)));
        }
        assert_eq!(images(&dataset).await?.len(), 1);
        Ok(())
    })
    .await
}

#[laravel::test]
async fn an_archive_waits_while_another_one_is_being_stored() -> laravel::Result<()> {
    let converter = Converter::start(|folder| photos(folder, &[photo(folder, 0, 'a')]));
    let app = converter.app();
    app.scope(async || {
        let dataset = collection(&user().await?).await?;
        let other = uploaded(&app, &dataset, 1).await?;
        let left = left_behind(&other, 'a').await?;
        let version = uploaded(&app, &dataset, 2).await?;
        send(&version).await?;
        work(&app).await;
        assert_eq!(
            (fresh(&version).await?.status, converter.starts()),
            (Status::Converting, 0)
        );

        // The other one fails after all, so its photo was not a duplicate.
        let id = other.id;
        db::query!("UPDATE dataset_versions SET status = 'failed' WHERE id = {id}")
            .update()
            .await?;
        app.command("conversions:clean").await.assert_successful();
        assert!(Image::find(left).await?.is_none());
        app.travel(2.minutes());
        work(&app).await;
        assert_eq!(fresh(&version).await?.status, Status::Ready);
        assert_eq!(images(&dataset).await?.len(), 1);
        Ok(())
    })
    .await
}

/// What a worker leaves that was killed while it stored a photo.
async fn left_behind(version: &DatasetVersion, mark: char) -> laravel::Result<laravel::str::Uuid> {
    let id = laravel::str::uuid7();
    let (dataset_id, version_id, checksum) = (version.dataset_id, version.id, mark.to_string().repeat(64));
    db::query!(
        "INSERT INTO images (id, dataset_id, version_id, name, checksum, state, created_at, updated_at)
         VALUES ({id}, {dataset_id}, {version_id}, 'left.jpg', {checksum}, 'waiting', now(), now())"
    )
    .insert()
    .await?;
    storage::disk("s3")?
        .put(&Image::original_key_of(version_id, id), "left")
        .await?;
    Ok(id)
}

#[laravel::test]
async fn a_new_attempt_removes_what_the_last_one_left() -> laravel::Result<()> {
    let converter = Converter::start(|folder| photos(folder, &[photo(folder, 0, 'a')]));
    let app = converter.app();
    app.scope(async || {
        let dataset = collection(&user().await?).await?;
        let version = uploaded(&app, &dataset, 1).await?;
        let left = left_behind(&version, 'a').await?;
        send(&version).await?;
        work(&app).await;

        assert_eq!(fresh(&version).await?.status, Status::Ready);
        let rows = images(&dataset).await?;
        assert_eq!(rows.len(), 1);
        assert_ne!(rows[0].id, left);
        assert!(
            !storage::disk("s3")?
                .exists(&Image::original_key_of(version.id, left))
                .await?
        );
        Ok(())
    })
    .await
}

#[laravel::test]
async fn an_archive_that_is_refused_leaves_nothing() -> laravel::Result<()> {
    type Case = (fn(&Path) -> bool, &'static str);
    let cases: [Case; 10] = [
        (
            |folder| give(folder, &json!({"ok": false, "reason": "This archive holds no photos"})),
            "This archive holds no photos",
        ),
        (|folder| give(folder, &json!({"ok": true, "meta": {}})), UNREADABLE),
        (
            |folder| {
                let answer = photo(folder, 0, 'a');
                fs::remove_file(folder.join("work/photos/0/small.jpg")).unwrap();
                symlink("/etc/passwd", folder.join("work/photos/0/small.jpg")).unwrap();
                photos(folder, &[answer])
            },
            UNREADABLE,
        ),
        (
            |folder| {
                let answer = photo(folder, 0, 'a');
                fs::rename(folder.join("work/photos"), folder.join("work/moved")).unwrap();
                symlink("moved", folder.join("work/photos")).unwrap();
                photos(folder, &[answer])
            },
            UNREADABLE,
        ),
        (
            |folder| {
                photos(
                    folder,
                    &[with(photo(folder, 0, 'a'), "folder", json!("photos/../photos/0"))],
                )
            },
            UNREADABLE,
        ),
        (
            |folder| photos(folder, &[with(photo(folder, 0, 'a'), "checksum", json!("short"))]),
            UNREADABLE,
        ),
        (
            |folder| {
                photos(
                    folder,
                    &[with(photo(folder, 0, 'a'), "checksum", json!("A".repeat(64)))],
                )
            },
            UNREADABLE,
        ),
        (
            |folder| photos(folder, &[with(photo(folder, 0, 'a'), "reason", json!("a\0b"))]),
            UNREADABLE,
        ),
        (
            |folder| photos(folder, &[with(photo(folder, 0, 'a'), "position", json!([500.0, 0.0]))]),
            UNREADABLE,
        ),
        (
            |folder| photos(folder, &[with(photo(folder, 0, 'a'), "name", json!("a\0b"))]),
            UNREADABLE,
        ),
    ];
    for (number, (case, reason)) in cases.into_iter().enumerate() {
        let converter = Converter::start(case);
        let app = converter.app();
        app.scope(async || {
            let dataset = collection(&user().await?).await?;
            let version = uploaded(&app, &dataset, 1).await?;
            // An earlier attempt may have come further.
            let left = left_behind(&version, 'a').await?;
            send(&version).await?;
            work(&app).await;

            let version = fresh(&version).await?;
            assert_eq!(version.status, Status::Failed, "case {number}");
            assert_eq!(version.failure_reason.as_deref(), Some(reason), "case {number}");
            assert!(images(&dataset).await?.is_empty(), "case {number}");
            assert!(
                !storage::disk("s3")?
                    .exists(&Image::original_key_of(version.id, left))
                    .await?
            );
            assert!(!has_archive(&version).await?);
            assert!(version.original_deleted_at.is_some());
            converter.assert_clean().await
        })
        .await?;
    }
    Ok(())
}

const UNREADABLE: &str = "This archive could not be read";

fn with(mut photo: Value, key: &str, value: Value) -> Value {
    photo[key] = value;
    photo
}

#[laravel::test]
async fn a_worker_that_was_replaced_adds_nothing() -> laravel::Result<()> {
    let is_ready = Arc::new(AtomicBool::new(false));
    let seen = is_ready.clone();
    let converter = Converter::start(move |folder| {
        // The answer waits until the version is no longer this worker's.
        if !seen.load(Ordering::Relaxed) {
            fs::write(folder.join("waits"), "").ok();
            while !seen.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        photos(folder, &[photo(folder, 0, 'a')])
    });
    let app = converter.app();
    app.scope(async || {
        let dataset = collection(&user().await?).await?;
        let version = uploaded(&app, &dataset, 1).await?;
        let id = version.id;
        let replace = async {
            while converter.starts() == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            db::query!("DELETE FROM scratch_reservations").delete().await.unwrap();
            is_ready.store(true, Ordering::Relaxed);
        };
        let (_, ()) = tokio::join!(app.job(ConvertVersion { version_id: id }), replace);

        assert_eq!(fresh(&version).await?.status, Status::Converting);
        assert!(images(&dataset).await?.is_empty());
        assert!(has_archive(&version).await?);
        Ok(())
    })
    .await
}

#[laravel::test]
async fn the_clean_up_deletes_archives_that_are_no_longer_needed(app: Application) -> laravel::Result<()> {
    let dataset = collection(&user().await?).await?;
    let mut versions = Vec::new();
    for (number, status) in [Status::Ready, Status::Failed, Status::Converting]
        .into_iter()
        .enumerate()
    {
        let mut version = uploaded(&app, &dataset, i32::try_from(number)?).await?;
        update!(version { status: status }).await?;
        versions.push(version);
    }
    let other = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let data = version_with(&app, &dataset_of(&user().await?).await?, "snow.tif", other).await?;
    app.command("conversions:clean").await.assert_successful();

    let mut left = Vec::new();
    for version in versions.iter().chain([&data]) {
        left.push(has_archive(version).await?);
    }
    assert_eq!(left, [false, false, true, true]);
    support::delete_original(&data).await
}

#[laravel::test]
async fn a_collection_cannot_be_shared(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = collection(&owner).await?;
    let message = "Photo collections cannot be shared yet.";
    for path in ["grants", "invitations"] {
        app.post(format!("/datasets/{}/{path}", dataset.id))
            .acting_as(&owner)
            .json(json!({"email": colleague.email}))
            .await
            .assert_invalid(&["email"])
            .assert_see(message);
    }

    // Also a grant that is there somehow opens nothing.
    grant(&dataset, &colleague, None).await?;
    let address = format!("/datasets/{}", dataset.id);
    app.get(&address).acting_as(&colleague).await.assert_not_found();
    app.get(&address).acting_as(&owner).await.assert_ok();
    app.get("/datasets")
        .acting_as(&colleague)
        .await
        .assert_dont_see(&dataset.title);

    // Nor does a project, or a level that is set somehow.
    let project = project_of(&colleague, ProjectAccess::Public).await?;
    let mut dataset = dataset;
    for project_id in [None, Some(project.id)] {
        update!(dataset {
            project_id: project_id,
            agreed_access: AgreedAccess::Public,
        })
        .await?;
        app.get(&address).await.assert_not_found();
        app.get(&address).acting_as(&colleague).await.assert_not_found();
    }
    Ok(())
}

#[laravel::test]
async fn an_archive_is_never_sent(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut version = uploaded(&app, &collection(&owner).await?, 1).await?;
    for status in [Status::Converting, Status::Ready, Status::Failed] {
        update!(version { status: status }).await?;
        for path in ["download", "raster/0/0/0", "vector/0/0/0"] {
            app.get(format!("/versions/{}/{path}", version.id))
                .acting_as(&owner)
                .await
                .assert_not_found();
        }
        app.get(format!("/versions/{}/style", version.id))
            .acting_as(&owner)
            .await
            .assert_not_found();
    }
    support::delete_original(&version).await
}

#[laravel::test]
async fn each_kind_of_dataset_takes_its_own_files(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let (data, photos) = (dataset_of(&owner).await?, collection(&owner).await?);
    for (dataset, name, message) in [
        (
            &data,
            "photo.JPG",
            "This is a photo. To add photos, create a new dataset and choose Photos",
        ),
        (&photos, "snow.tif", "Upload a zip archive of JPEG photos"),
        (&photos, "photo.jpg", "Put your photos in a zip archive and upload that"),
    ] {
        app.post(format!("/datasets/{}/versions", dataset.id))
            .acting_as(&owner)
            .json(json!({"name": name, "size": 100}))
            .await
            .assert_invalid(&["name"])
            .assert_see(message);
    }
    let address = format!("/datasets/{}/versions", photos.id);
    app.post(address)
        .acting_as(&owner)
        .json(json!({"name": "Walk.ZIP", "size": 100}))
        .await
        .assert_successful();
    let version = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(photos.id))
        .first_or_fail()
        .await?;
    assert_eq!(version.kind, Kind::Images);
    // The backup leaves archives out by this name.
    assert_eq!(
        version.original_key,
        format!("originals/{}/source.photos.zip", version.id)
    );
    Ok(())
}

#[laravel::test]
async fn deleting_a_collection_deletes_its_photos() -> laravel::Result<()> {
    let converter = Converter::start(|folder| photos(folder, &[photo(folder, 0, 'a')]));
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let dataset = collection(&owner).await?;
        let version = uploaded(&app, &dataset, 1).await?;
        send(&version).await?;
        work(&app).await;
        let image = images(&dataset).await?.remove(0);
        assert!(!stored(&image).await?.is_empty());

        app.delete(format!("/datasets/{}", dataset.id))
            .form([("confirmation", "delete")])
            .acting_as(&owner)
            .await
            .assert_redirect_to("/datasets");
        app.command("deletions:clean").await.assert_successful();
        assert!(images(&dataset).await?.is_empty());
        assert!(stored(&image).await?.is_empty());
        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_collection_that_is_deleted_while_it_is_stored_leaves_nothing() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        std::thread::sleep(Duration::from_millis(1500));
        photos(folder, &[photo(folder, 0, 'a')])
    });
    let app = converter.app();
    app.scope(async || {
        let owner = user().await?;
        let dataset = collection(&owner).await?;
        let version = uploaded(&app, &dataset, 1).await?;
        let left = left_behind(&version, 'b').await?;
        let delete = async {
            while converter.starts() == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            deletions::delete(&dataset).await
        };
        let (_, deleted) = tokio::join!(app.job(ConvertVersion { version_id: version.id }), delete);
        deleted?;

        assert!(images(&dataset).await?.is_empty());
        let disk = storage::disk("s3")?;
        assert!(!disk.exists(&Image::original_key_of(version.id, left)).await?);
        converter.assert_clean().await
    })
    .await
}
