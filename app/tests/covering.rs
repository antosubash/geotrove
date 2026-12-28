//! How the faces and number plates in photos get covered, and that no photo counts as covered before it is.

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::jobs::CoverPhotos;
use app::models::{Dataset, DatasetVersion, Image, ImageSize, ImageState};
use app::services::deletions;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::{db, storage};
use serde_json::Value;
use support::converter::{Converter, fresh, give};
use support::photos::{archive_of, covered_photo, photo};
use support::{dataset_of, user};

const SIZES: [ImageSize; 3] = ImageSize::ALL;

fn order(folder: &Path) -> Value {
    serde_json::from_slice(&fs::read(folder.join("job.json")).unwrap()).unwrap()
}

/// Writes copies as the converter does. Their content is what the photo held, and a word.
fn covered(folder: &Path, number: usize) -> Value {
    let copies = folder.join(format!("work/photos/{number}"));
    fs::create_dir_all(&copies).unwrap();
    let source = fs::read_to_string(folder.join(format!("source/{number}.jpg"))).unwrap();
    for size in SIZES {
        fs::write(copies.join(size.file_name()), format!("covered {source}")).unwrap();
    }
    json!({
        "folder": format!("photos/{number}"),
        "areas": [{"edges": [0.1, 0.2, 0.3, 0.4], "shows": "face"}],
        "unsure": [{"edges": [0.1, 0.2, 0.3, 0.4], "reason": "low_score"}],
    })
}

fn answer(folder: &Path, photos: &[Value]) -> bool {
    let models = [json!({"name": "a model", "version": "1"})];
    give(
        folder,
        &json!({"ok": true, "meta": {"models": models, "photos": photos}}),
    )
}

fn cover_all(folder: &Path) -> bool {
    let count = order(folder)["photos"].as_array().unwrap().len();
    let photos: Vec<_> = (0..count).map(|number| covered(folder, number)).collect();
    answer(folder, &photos)
}

async fn work(app: &Application) {
    app.command("queue:work --queue=photos --stop-when-empty")
        .await
        .assert_successful();
}

async fn send(version: &DatasetVersion) -> laravel::Result<()> {
    CoverPhotos { version_id: version.id }.dispatch().await?;
    Ok(())
}

async fn collection() -> laravel::Result<(Dataset, DatasetVersion)> {
    let dataset = dataset_of(&user().await?).await?;
    let version = archive_of(&dataset).await?;
    Ok((dataset, version))
}

/// What the copy of a photo that is shown holds.
async fn shown(image: &Image, size: ImageSize) -> laravel::Result<String> {
    let image = Image::find_or_fail(image.id).await?;
    let key = Image::copy_key(image.version_id, image.id, image.current_run_id.unwrap(), size);
    let copy = storage::disk("s3")?.get(&key).await?;
    Ok(String::from_utf8(copy.to_vec())?)
}

async fn assert_untouched(before: &Image) -> laravel::Result<()> {
    let now = Image::find_or_fail(before.id).await?;
    assert_eq!(
        (now.state, now.current_run_id),
        (ImageState::Waiting, before.current_run_id)
    );
    assert_eq!(shown(before, ImageSize::Full).await?, "full.jpg");
    Ok(())
}

#[laravel::test]
async fn a_photo_is_shown_covered_with_a_record_of_what_was_found() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        let expected = json!({"kind": "cover", "photos": [{"find": true, "areas": []}], "time_limit": 3600});
        assert_eq!(order(folder), expected);
        cover_all(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let id = version.id;
        db::query!("UPDATE dataset_versions SET derived_bytes = 100 WHERE id = {id}")
            .update()
            .await?;
        let before = photo(&version, "a.jpg", None).await?;
        send(&version).await?;
        work(&app).await;

        let after = Image::find_or_fail(before.id).await?;
        assert_eq!(after.state, ImageState::Cleaned);
        assert_ne!(after.current_run_id, before.current_run_id);
        for size in SIZES {
            assert_eq!(shown(&after, size).await?, "covered full.jpg");
        }
        // Three times "covered full.jpg" in place of the names of the three sizes.
        assert_eq!(fresh(&version).await?.derived_bytes, Some(100 + 3 * 16 - 9 - 10 - 8));

        let run_id = after.current_run_id.unwrap();
        let run = db::query!("SELECT models, areas, unsure FROM image_runs WHERE id = {run_id}")
            .select_one()
            .await?
            .unwrap();
        assert_eq!(
            run.try_get::<Value>("models")?,
            json!([{"name": "a model", "version": "1"}])
        );
        let edges = json!([0.1, 0.2, 0.3, 0.4]);
        assert_eq!(
            run.try_get::<Value>("areas")?,
            json!([{"edges": edges, "shows": "face"}])
        );
        assert_eq!(
            run.try_get::<Value>("unsure")?,
            json!([{"edges": edges, "reason": "low_score"}])
        );
        // The original stays as it is.
        let original = storage::disk("s3")?.get(before.original_key.as_ref().unwrap()).await?;
        assert_eq!(original, b"original".as_slice());
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_large_collection_is_covered_in_batches() -> laravel::Result<()> {
    let converter = Converter::start(cover_all);
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        for number in 0..23 {
            photo(&version, &format!("{number}.jpg"), None).await?;
        }
        send(&version).await?;
        work(&app).await;
        let left = Image::query()
            .filter(Image::state.ne(ImageState::Cleaned))
            .count()
            .await?;
        assert_eq!((left, converter.starts()), (0, 3));
        Ok(())
    })
    .await
}

#[laravel::test]
async fn an_answer_that_cannot_be_trusted_covers_nothing() -> laravel::Result<()> {
    fn with(folder: &Path, key: &str, value: Value) -> bool {
        let mut photo = covered(folder, 0);
        photo[key] = value;
        answer(folder, &[photo])
    }
    let cases: [fn(&Path) -> bool; 9] = [
        |folder| {
            give(
                folder,
                &json!({"ok": true, "meta": {"photos": [{"folder": "photos/0"}]}}),
            )
        },
        // Without a model, nobody has looked.
        |folder| {
            let photos = [covered(folder, 0)];
            give(folder, &json!({"ok": true, "meta": {"models": [], "photos": photos}}))
        },
        |folder| answer(folder, &[]),
        |folder| {
            let photo = covered(folder, 0);
            answer(folder, &[photo.clone(), photo])
        },
        |folder| with(folder, "areas", Value::Null),
        |folder| {
            with(
                folder,
                "areas",
                json!([{"edges": [0.1, 0.2, 1.3, 0.4], "shows": "face"}]),
            )
        },
        |folder| {
            with(
                folder,
                "unsure",
                json!([{"edges": [0.1, 0.2, 0.3, 0.4], "reason": "mood"}]),
            )
        },
        |folder| with(folder, "folder", json!("photos/../../source")),
        |folder| {
            let photo = covered(folder, 0);
            fs::remove_file(folder.join("work/photos/0/small.jpg")).unwrap();
            symlink("/etc/passwd", folder.join("work/photos/0/small.jpg")).unwrap();
            answer(folder, &[photo])
        },
    ];
    for case in cases {
        let converter = Converter::start(case);
        let app = converter.app();
        app.scope(async || {
            let (_, version) = collection().await?;
            let before = photo(&version, "a.jpg", None).await?;
            send(&version).await?;
            work(&app).await;
            assert_untouched(&before).await?;
            converter.assert_clean().await
        })
        .await?;
    }
    Ok(())
}

#[laravel::test]
async fn a_photo_that_cannot_be_covered_fails_alone() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        let broken = json!({"reason": "This photo is damaged"});
        answer(folder, &[covered(folder, 0), broken, covered(folder, 2)])
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let mut photos = Vec::new();
        for name in ["a.jpg", "b.jpg", "c.jpg"] {
            photos.push(photo(&version, name, None).await?);
        }
        send(&version).await?;
        work(&app).await;
        let mut states = Vec::new();
        for photo in &photos {
            states.push(Image::find_or_fail(photo.id).await?.state);
        }
        assert_eq!(states, [ImageState::Cleaned, ImageState::Failed, ImageState::Cleaned]);
        let failed = Image::find_or_fail(photos[1].id).await?;
        let reason = "Faces and number plates could not be covered. This photo is damaged.";
        assert_eq!(failed.failure_reason.as_deref(), Some(reason));
        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_batch_that_is_refused_is_tried_photo_by_photo() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        let is_large = |number: usize| {
            fs::read_to_string(folder.join(format!("source/{number}.jpg"))).is_ok_and(|text| text == "large")
        };
        if (0..2).any(is_large) {
            give(folder, &json!({"ok": false, "reason": "Too large"}))
        } else {
            cover_all(folder)
        }
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let (good, large) = (
            photo(&version, "a.jpg", None).await?,
            photo(&version, "b.jpg", None).await?,
        );
        let key = Image::copy_key(version.id, large.id, large.current_run_id.unwrap(), ImageSize::Full);
        storage::disk("s3")?.put(&key, "large").await?;
        send(&version).await?;
        work(&app).await;
        assert_eq!(Image::find_or_fail(good.id).await?.state, ImageState::Cleaned);
        assert_eq!(Image::find_or_fail(large.id).await?.state, ImageState::Failed);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_worker_that_was_replaced_covers_nothing() -> laravel::Result<()> {
    let is_ready = Arc::new(AtomicBool::new(false));
    let seen = is_ready.clone();
    let converter = Converter::start(move |folder| {
        while !seen.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(10));
        }
        cover_all(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let before = photo(&version, "a.jpg", None).await?;
        let replace = async {
            while converter.starts() == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            db::query!("DELETE FROM scratch_reservations").delete().await.unwrap();
            is_ready.store(true, Ordering::Relaxed);
        };
        let (_, ()) = tokio::join!(app.job(CoverPhotos { version_id: version.id }), replace);
        assert_untouched(&before).await
    })
    .await
}

#[laravel::test]
async fn a_collection_deleted_in_the_meantime_leaves_no_files() -> laravel::Result<()> {
    let may_answer = Arc::new(AtomicBool::new(false));
    let seen = may_answer.clone();
    let converter = Converter::start(move |folder| seen.load(Ordering::Relaxed) && cover_all(folder));
    let app = converter.app();
    app.scope(async || {
        let (dataset, version) = collection().await?;
        photo(&version, "a.jpg", None).await?;
        let delete = async {
            while converter.starts() == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            deletions::delete(&dataset).await.unwrap();
            may_answer.store(true, Ordering::Relaxed);
        };
        let (_, ()) = tokio::join!(app.job(CoverPhotos { version_id: version.id }), delete);
        assert!(
            !storage::disk("s3")?
                .directory_exists(&Image::folder_of(version.id))
                .await?
        );
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn photos_whose_job_got_lost_are_sent_again_but_not_failed_ones() -> laravel::Result<()> {
    let tries = Arc::new(AtomicUsize::new(0));
    let counter = tries.clone();
    let converter = Converter::start(move |folder| {
        counter.fetch_add(1, Ordering::Relaxed);
        cover_all(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let lost = photo(&version, "a.jpg", None).await?;
        let failed = photo(&version, "b.jpg", None).await?;
        let id = failed.id;
        db::query!("UPDATE images SET state = 'failed' WHERE id = {id}")
            .update()
            .await?;

        // Its job may be on the way still.
        app.command("conversions:clean").await.assert_successful();
        work(&app).await;
        assert_eq!(tries.load(Ordering::Relaxed), 0);
        app.travel(11.minutes());
        app.command("conversions:clean").await.assert_successful();
        work(&app).await;
        assert_eq!(Image::find_or_fail(lost.id).await?.state, ImageState::Cleaned);
        assert_eq!(Image::find_or_fail(failed.id).await?.state, ImageState::Failed);
        assert_eq!(tries.load(Ordering::Relaxed), 1);
        Ok(())
    })
    .await
}

#[laravel::test]
async fn uncovered_copies_are_deleted_a_day_after_they_were_replaced() -> laravel::Result<()> {
    let converter = Converter::start(cover_all);
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let before = photo(&version, "a.jpg", None).await?;
        let waiting = photo(&version, "b.jpg", None).await?;
        send(&version).await?;
        work(&app).await;
        let id = waiting.id;
        let run_id = waiting.current_run_id;
        db::query!("UPDATE images SET state = 'waiting', current_run_id = {run_id} WHERE id = {id}")
            .update()
            .await?;
        let old = Image::copy_key(version.id, before.id, before.current_run_id.unwrap(), ImageSize::Full);
        let disk = storage::disk("s3")?;

        // A backup that has begun still needs them.
        app.travel(23.hours());
        app.command("conversions:clean").await.assert_successful();
        assert!(disk.exists(&old).await?);
        app.travel(2.hours());
        app.command("conversions:clean").await.assert_successful();
        assert!(!disk.exists(&old).await?);
        assert_eq!(shown(&before, ImageSize::Small).await?, "covered full.jpg");
        assert_eq!(shown(&waiting, ImageSize::Full).await?, "full.jpg");
        let runs = db::query!("SELECT count(*) FROM image_runs").scalar::<i64>().await?;
        assert_eq!(runs, Some(2));
        Ok(())
    })
    .await
}

/// How many times the clean-up has something to do, an hour apart.
async fn hours(app: &Application, count: usize) {
    for _ in 0..count {
        app.travel(61.minutes());
        app.command("conversions:clean").await.assert_successful();
        work(app).await;
    }
}

#[laravel::test]
async fn a_photo_that_always_ends_in_an_error_does_not_keep_the_others_and_is_given_up() -> laravel::Result<()> {
    let bad = Arc::new(AtomicUsize::new(0));
    let counter = bad.clone();
    let converter = Converter::start(move |folder| {
        let count = order(folder)["photos"].as_array().unwrap().len();
        let is_bad = |number: usize| {
            fs::read_to_string(folder.join(format!("source/{number}.jpg"))).is_ok_and(|text| text == "bad")
        };
        if (0..count).any(is_bad) {
            counter.fetch_add(1, Ordering::Relaxed);
            // It stops without a result.
            return answer(folder, &[]);
        }
        cover_all(folder)
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let mut photos = Vec::new();
        for number in 0..12 {
            photos.push(photo(&version, &format!("{number}.jpg"), None).await?);
        }
        let key = Image::copy_key(
            version.id,
            photos[0].id,
            photos[0].current_run_id.unwrap(),
            ImageSize::Full,
        );
        storage::disk("s3")?.put(&key, "bad").await?;
        send(&version).await?;
        work(&app).await;
        for photo in &photos[1..] {
            assert_eq!(Image::find_or_fail(photo.id).await?.state, ImageState::Cleaned);
        }
        // Once with others, once alone, and then not before an hour has passed.
        assert_eq!(bad.load(Ordering::Relaxed), 2);
        app.command("conversions:clean").await.assert_successful();
        work(&app).await;
        assert_eq!(bad.load(Ordering::Relaxed), 2);
        assert_eq!(Image::find_or_fail(photos[0].id).await?.state, ImageState::Waiting);

        hours(&app, 90).await;
        let given_up = Image::find_or_fail(photos[0].id).await?;
        assert_eq!(
            (given_up.state, given_up.current_run_id),
            (ImageState::Failed, photos[0].current_run_id)
        );
        assert_eq!(bad.load(Ordering::Relaxed), 9);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_crowd_with_very_many_doubts_is_covered() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        let mut photo = covered(folder, 0);
        photo["unsure"] = vec![photo["unsure"][0].clone(); 1500].into();
        answer(folder, &[photo])
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let photo = photo(&version, "a.jpg", None).await?;
        send(&version).await?;
        work(&app).await;
        assert_eq!(Image::find_or_fail(photo.id).await?.state, ImageState::Cleaned);
        let doubts = db::query!("SELECT max(jsonb_array_length(unsure))::bigint FROM image_runs")
            .scalar::<i64>()
            .await?;
        assert_eq!(doubts, Some(1500));
        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_large_collection_lets_others_have_their_turn() -> laravel::Result<()> {
    let converter = Converter::start(cover_all);
    let app = converter.app();
    app.scope(async || {
        let (_, large) = collection().await?;
        for number in 0..11 {
            photo(&large, &format!("{number}.jpg"), None).await?;
        }
        let (_, small) = collection().await?;
        photo(&small, "a.jpg", None).await?;
        send(&large).await?;
        send(&small).await?;
        app.command("queue:work --queue=photos --max-jobs=2")
            .await
            .assert_successful();
        let left = Image::query()
            .filter(Image::state.eq(ImageState::Waiting))
            .get()
            .await?;
        let left: Vec<_> = left.iter().map(|image| image.version_id).collect();
        assert_eq!(left, [large.id]);
        Ok(())
    })
    .await
}

#[laravel::test]
async fn marked_places_are_covered_without_another_search() -> laravel::Result<()> {
    // Those that a person waits for come first, and not together with photos that take long to search.
    let orders = Arc::new(Mutex::new(Vec::new()));
    let log = orders.clone();
    let converter = Converter::start(move |folder| {
        let order = order(folder);
        let find = order["photos"][0]["find"] == true;
        log.lock().unwrap().push(order["photos"].clone());
        let mut photo = covered(folder, 0);
        if find {
            return answer(folder, &[photo]);
        }
        photo.as_object_mut().unwrap().retain(|key, _| key == "folder");
        give(folder, &json!({"ok": true, "meta": {"photos": [photo]}}))
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        photo(&version, "a.jpg", None).await?;
        let doubt = json!({"edges": [0.5, 0.5, 0.6, 0.6], "reason": "small_face"});
        // This one is settled once a person has covered all of it.
        let large = json!({"edges": [0.71, 0.71, 0.79, 0.79], "reason": "too_large"});
        let mut marked = covered_photo(&version, "b.jpg", &json!([large, doubt])).await?;
        let face = json!({"edges": [0.1, 0.1, 0.2, 0.2], "shows": "face"});
        let run_id = marked.current_run_id;
        let areas = json!([face]);
        db::query!("UPDATE image_runs SET areas = {areas} WHERE id = {run_id}")
            .update()
            .await?;
        let edges = json!([0.7, 0.7, 0.8, 0.8]);
        update!(marked {
            state: ImageState::Waiting,
            original_key: None,
            cover_areas: json!([edges])
        })
        .await?;
        send(&version).await?;
        work(&app).await;

        assert_eq!(
            *orders.lock().unwrap(),
            [
                json!([{"find": false, "areas": [edges]}]),
                json!([{"find": true, "areas": []}])
            ]
        );
        let after = Image::find_or_fail(marked.id).await?;
        // It has to be checked again.
        assert_eq!((after.state, after.cover_areas), (ImageState::Cleaned, None));
        assert_eq!(shown(&marked, ImageSize::Full).await?, "covered full.jpg");
        let run_id = after.current_run_id.unwrap();
        let run = db::query!(
            "SELECT models, areas, unsure, checked_at IS NULL AS unchecked FROM image_runs WHERE id = {run_id}"
        )
        .select_one()
        .await?
        .unwrap();
        assert_eq!(run.try_get::<Value>("models")?[0]["name"], "a model");
        assert_eq!(
            run.try_get::<Value>("areas")?,
            json!([face, {"edges": edges, "shows": "hand"}])
        );
        assert_eq!(run.try_get::<Value>("unsure")?, json!([doubt]));
        assert!(run.try_get::<bool>("unchecked")?);
        converter.assert_clean().await
    })
    .await
}

#[laravel::test]
async fn a_photo_whose_marked_places_cannot_be_covered_stays_unchecked() -> laravel::Result<()> {
    let converter = Converter::start(|folder| {
        give(
            folder,
            &json!({"ok": true, "meta": {"photos": [{"reason": "It is damaged"}]}}),
        )
    });
    let app = converter.app();
    app.scope(async || {
        let (_, version) = collection().await?;
        let mut image = covered_photo(&version, "a.jpg", &json!([])).await?;
        let marked = json!([[0.7, 0.7, 0.8, 0.8]]);
        update!(image {
            state: ImageState::Waiting,
            cover_areas: marked.clone()
        })
        .await?;
        send(&version).await?;
        work(&app).await;
        let after = Image::find_or_fail(image.id).await?;
        assert_eq!(
            (after.state, after.current_run_id, after.cover_areas),
            (ImageState::Failed, image.current_run_id, Some(marked))
        );
        Ok(())
    })
    .await
}
