//! Deleting a single photo of a collection for good.

mod support;

use app::models::{AccessLog, Action, DatasetVersion, Deed, Image, ImageDeletion, ImageSize, ImageState};
use app::services::deletions;
use app::services::large_files::LargeFiles;
use laravel::model::update;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use support::photos::{PLACE, archive_of, covered_photo, photo};
use support::{comparable, dataset_of, people, user};

async fn stored(image: &Image) -> laravel::Result<usize> {
    let files = storage::disk("s3")?.all_files(&Image::folder(image.version_id, image.id));

    Ok(files.try_collect::<Vec<String>>().await?.len())
}

async fn is_settled(image: &Image) -> laravel::Result<bool> {
    let listed = ImageDeletion::query()
        .filter(ImageDeletion::image_id.eq(image.id))
        .first_or_fail()
        .await?;

    Ok(listed.files_deleted_at.is_some())
}

#[laravel::test]
async fn deleting_a_photo_leaves_no_file_and_no_answer(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut version = archive_of(&dataset).await?;
    let image = photo(&version, "a.jpg", Some(PLACE)).await?;
    let neighbour = photo(&version, "b.jpg", Some(PLACE)).await?;
    // The files of `photo` hold "original" and their own names.
    let copies: usize = ImageSize::ALL.iter().map(|size| size.file_name().len()).sum();
    let bytes = i64::try_from("original".len() + copies)?;
    update!(version {
        derived_bytes: 2 * bytes
    })
    .await?;

    app.delete(format!("/images/{}", image.id))
        .acting_as(&owner)
        .await
        .assert_no_content();

    assert_eq!((stored(&image).await?, stored(&neighbour).await?), (0, 4));
    assert!(Image::find(neighbour.id).await?.is_some());
    assert_eq!(
        DatasetVersion::find_or_fail(version.id).await?.derived_bytes,
        Some(bytes)
    );
    let missing = laravel::str::uuid7().to_string();
    let id = image.id.to_string();
    for end in ["/small", "/medium", "/full", "/original"] {
        let [gone, never] = [&id, &missing].map(async |id| {
            let answer = app.get(format!("/images/{id}{end}")).acting_as(&owner).await;
            assert_eq!(answer.status(), 404, "{end}");
            comparable(&answer, id)
        });
        assert_eq!(gone.await, never.await);
    }
    // Also when done twice.
    app.delete(format!("/images/{id}"))
        .acting_as(&owner)
        .await
        .assert_not_found();
    let map = app
        .get(format!("/datasets/{}/images.geojson", dataset.id))
        .acting_as(&owner)
        .await;
    assert!(!map.text().contains(&id));

    let line = AccessLog::query().first_or_fail().await?;
    assert_eq!(
        (line.action, line.user_id, line.image_id),
        (Action::DeletePhoto, Some(owner.id), Some(image.id))
    );
    let details = line.details.unwrap();
    assert_eq!(details.by, owner.name_and_address());
    assert_eq!(
        details.deed,
        Deed::PhotoDeleted {
            photo: "a.jpg".to_owned()
        }
    );
    app.get(format!("/datasets/{}/log", dataset.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("photo_deleted");
    Ok(())
}

/// Then the archive counts as a whole, and one photo less must not make the others count as nothing.
#[laravel::test]
async fn an_archive_that_nobody_measured_stays_unmeasured(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let image = photo(&version, "a.jpg", None).await?;
    assert_eq!(version.derived_bytes, None);
    app.delete(format!("/images/{}", image.id))
        .acting_as(&owner)
        .await
        .assert_no_content();
    assert_eq!(DatasetVersion::find_or_fail(version.id).await?.derived_bytes, None);
    Ok(())
}

/// A worker that covers it may have looked just before. Here the test stores what such a worker would.
#[laravel::test]
async fn what_is_stored_of_a_deleted_photo_later_is_removed_too(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    let image = photo(&version, "a.jpg", None).await?;
    app.delete(format!("/images/{}", image.id))
        .acting_as(&owner)
        .await
        .assert_no_content();
    app.command("deletions:clean").await.assert_successful();
    assert!(!is_settled(&image).await?);

    let late = Image::copy_key(version.id, image.id, laravel::str::uuid7(), ImageSize::Full);
    storage::disk("s3")?.put(&late, "late").await?;
    app.travel(3.hours());
    app.command("deletions:clean").await.assert_successful();
    assert_eq!(stored(&image).await?, 0);
    assert!(is_settled(&image).await?);
    Ok(())
}

#[laravel::test]
async fn a_photo_can_be_deleted_in_every_state(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = archive_of(&dataset_of(&owner).await?).await?;
    for state in [
        ImageState::Waiting,
        ImageState::Cleaned,
        ImageState::Checked,
        ImageState::Failed,
    ] {
        let mut image = photo(&version, &format!("{state:?}.jpg"), None).await?;
        update!(image { state: state }).await?;
        app.delete(format!("/images/{}", image.id))
            .acting_as(&owner)
            .await
            .assert_no_content();
        assert!(Image::find(image.id).await?.is_none(), "{state:?}");
    }
    Ok(())
}

#[laravel::test]
async fn nobody_else_deletes_a_photo(app: Application) -> laravel::Result<()> {
    let mut people = people().await?;
    let version = archive_of(&people.dataset).await?;
    let image = covered_photo(&version, "a.jpg", &json!([])).await?;
    people.refused.push(("colleague", Some(people.colleague.clone())));
    for (name, person) in &people.refused {
        let request = app.delete(format!("/images/{}", image.id));
        let answer = match person {
            Some(person) => request.acting_as(person).await,
            None => request.await,
        };
        assert_eq!(answer.status(), 404, "{name}");
    }
    assert_eq!(stored(&image).await?, 4);
    assert!(Image::find(image.id).await?.is_some());
    // The files of a photo that is still there stay, whatever a job says.
    deletions::remove_files_of_photo(&*app.resolve::<LargeFiles>().await, version.id, image.id).await?;
    assert_eq!(stored(&image).await?, 4);
    Ok(())
}
