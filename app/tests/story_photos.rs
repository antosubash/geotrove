//! Photos in a story: each reader gets those that they may open now, and nothing says that there were more.
mod support;

use app::models::{AgreedAccess, Dataset, Image, ImageState, PresentationKind, ProjectAccess, Role, User};
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::photos::{archive_of, check, photo};
use support::presentations::{Case, case, now, publish, save};
use support::{dataset_of, project_of, user};

/// A checked photo in a collection of this owner, open to everyone or to nobody else.
async fn photo_of(owner: &User, access: Option<AgreedAccess>) -> laravel::Result<Image> {
    let dataset = dataset_of(owner).await?;
    let version = archive_of(&dataset).await?;
    let image = photo(&version, "harvest.jpg", None).await?;
    check(&image).await?;
    let mut dataset = Dataset::find_or_fail(dataset.id).await?;
    update!(dataset { agreed_access: access }).await?;

    Image::find_or_fail(image.id).await
}

fn story(images: &[Uuid]) -> Value {
    let sections: Vec<_> = images
        .iter()
        .enumerate()
        .map(|(index, image)| {
            json!({ "id": format!("s{index}"), "photo": { "id": format!("p{index}"), "image_id": image, "description": "Stubble" } })
        })
        .collect();

    json!({ "title": "Two dry years", "sections": sections })
}

async fn published(app: &Application, it: &Case, images: &[Uuid]) -> laravel::Result<()> {
    let project = project_of(&it.author, ProjectAccess::Public).await?;
    save(app, &it.made, &it.author, 0, &story(images)).await.assert_ok();
    publish(app, &it.made, &it.author, project.id, 1)
        .await
        .assert_valid(&[]);

    Ok(())
}

/// The page as this reader gets it, and as text.
async fn read(app: &Application, it: &Case, reader: &User) -> (Value, Value, String) {
    let page = app
        .get(format!("/presentations/{}", it.made.id))
        .acting_as(reader)
        .await;
    page.assert_ok();
    let content = page.assert_inertia().prop("content").cloned().expect("the content");
    let photos = page.assert_inertia().prop("photos").cloned().expect("the photos");

    (content["sections"].clone(), photos, page.text())
}

#[laravel::test]
async fn a_photo_comes_with_its_licence_and_credit(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let mut image = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    update!(image {
        credit: Some("R. Gauge".to_owned())
    })
    .await?;
    published(&app, &it, &[image.id]).await?;

    let (sections, photos, _) = read(&app, &it, &user().await?).await;
    assert_eq!(sections[0]["photo"]["image_id"], json!(image.id));
    assert_eq!(photos[image.id.to_string()]["licence"], "CC-BY-4.0");
    assert_eq!(photos[image.id.to_string()]["credit"], "R. Gauge");

    Ok(())
}

#[laravel::test]
async fn what_hides_a_photo_in_its_collection_hides_it_in_a_story(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let image = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    published(&app, &it, &[image.id]).await?;
    let reader = user().await?;

    let gone = async |mut image: Image, what: &str| -> laravel::Result<()> {
        // Also from the author, who sees it in the collection still.
        for person in [&reader, &it.author] {
            let (sections, photos, text) = read(&app, &it, person).await;
            assert_eq!(sections, json!([]), "{what}");
            assert_eq!(photos, json!({}), "{what}");
            assert!(!text.contains(&image.id.to_string()), "{what}");
        }
        update!(image {
            state: ImageState::Checked,
            withheld_at: None::<laravel::time::Timestamp>
        })
        .await?;
        Ok(())
    };

    let mut changed = image.clone();
    update!(changed {
        withheld_at: Some(laravel::now())
    })
    .await?;
    gone(changed, "withheld").await?;
    let mut changed = Image::find_or_fail(image.id).await?;
    update!(changed {
        state: ImageState::Cleaned
    })
    .await?;
    gone(changed, "not checked again").await?;
    app.post(format!("/images/{}/reports", image.id))
        .json(json!({ "reason": "private", "note": "That is me." }))
        .acting_as(&reader)
        .await
        .assert_redirect_contains("/");
    gone(Image::find_or_fail(image.id).await?, "reported").await?;

    Ok(())
}

#[laravel::test]
async fn a_closed_collection_and_a_closed_licence_leave_no_trace(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let closed = photo_of(&it.author, None).await?;
    let mut private_licence = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    update!(private_licence {
        licence: Some("All rights reserved".to_owned())
    })
    .await?;
    published(&app, &it, &[closed.id, private_licence.id]).await?;

    let (sections, photos, text) = read(&app, &it, &user().await?).await;
    assert_eq!((sections, photos), (json!([]), json!({})));
    assert!(!text.contains(&closed.id.to_string()) && !text.contains(&private_licence.id.to_string()));
    let guest = app.get(format!("/presentations/{}", it.made.id)).await;
    assert!(!guest.text().contains(&private_licence.id.to_string()));

    Ok(())
}

#[laravel::test]
async fn an_author_chooses_only_what_they_may_open(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let theirs = photo_of(&user().await?, None).await?;
    let refused = async |image: Uuid| {
        let answer = save(&app, &it.made, &it.author, 0, &story(&[image])).await;
        answer.assert_unprocessable();
        answer.text()
    };
    assert_eq!(
        refused(theirs.id).await,
        refused(laravel::str::uuid7()).await,
        "a hidden photo answers like a missing one"
    );

    // One that is stored stays, so that losing access does not stop the author from saving.
    let mut own = photo_of(&it.author, None).await?;
    save(&app, &it.made, &it.author, 0, &story(&[own.id])).await.assert_ok();
    update!(own {
        state: ImageState::Cleaned
    })
    .await?;
    let mut content = now(&it.made).await?.draft;
    content["title"] = json!("Three dry years");
    save(&app, &it.made, &it.author, 1, &content).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_deleted_photo_is_taken_out_of_drafts_and_what_is_published(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let image = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    published(&app, &it, &[image.id]).await?;

    app.delete(format!("/images/{}", image.id)).acting_as(&it.author).await;
    let stored = now(&it.made).await?;
    let (draft, published) = (
        stored.draft.to_string(),
        stored.published.expect("still published").to_string(),
    );
    assert!(!draft.contains(&image.id.to_string()) && !published.contains(&image.id.to_string()));
    assert_eq!(stored.revision, 2);

    Ok(())
}

#[laravel::test]
async fn before_publishing_the_author_hears_which_photos_readers_miss(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let open = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    let mut closed_licence = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    update!(closed_licence {
        licence: Some("All rights reserved".to_owned())
    })
    .await?;
    let public = project_of(&it.author, ProjectAccess::Public).await?;
    save(&app, &it.made, &it.author, 0, &story(&[open.id, closed_licence.id]))
        .await
        .assert_ok();

    let page = app
        .get(format!("/presentations/{}/publish", it.made.id))
        .acting_as(&it.author)
        .await;
    let used = page.assert_inertia().prop("used").cloned().expect("the parts");
    let projects = page.assert_inertia().prop("projects").cloned().expect("the projects");
    assert_eq!(used.as_array().map(Vec::len), Some(2), "{used}");
    assert_eq!(used[1]["is_licence_closed"], true);
    let chosen = projects
        .as_array()
        .and_then(|all| all.iter().find(|one| one["id"] == json!(public.id)))
        .expect("the project");
    assert_eq!(chosen["missing"], json!([1]));

    Ok(())
}

#[laravel::test]
async fn an_author_looks_through_the_photos_that_others_can_get(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let image = photo_of(&it.author, None).await?;
    let mut hidden = photo_of(&it.author, None).await?;
    update!(hidden {
        withheld_at: Some(laravel::now())
    })
    .await?;
    let props = async |query: String, only: &str| {
        let page = app
            .get(format!("/presentations/{}/edit{query}", it.made.id))
            .acting_as(&it.author)
            .await;
        let asked = page.assert_ok().assert_inertia().reload_only(&[only]).await;
        asked.prop(only).cloned().expect("the prop")
    };

    let collections = props(String::new(), "collections").await;
    assert_eq!(collections.as_array().map(Vec::len), Some(2), "{collections}");
    let choices = props(format!("?collection={}", image.dataset_id), "photo_choices").await;
    assert_eq!(choices["data"][0]["id"], json!(image.id));
    let none = props(format!("?collection={}", hidden.dataset_id), "photo_choices").await;
    assert_eq!(none["data"], json!([]));

    Ok(())
}

#[laravel::test]
async fn what_passes_to_the_project_owner_holds_only_their_photos(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let private = photo_of(&it.author, None).await?;
    let open = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    let theirs = user().await?;
    let mut hidden = photo_of(&theirs, Some(AgreedAccess::Public)).await?;
    let owner = user().await?;
    let project = project_of(&owner, ProjectAccess::Public).await?;
    support::member(&project, &it.author, Role::Contributor, None).await?;
    save(&app, &it.made, &it.author, 0, &story(&[private.id, open.id, hidden.id]))
        .await
        .assert_ok();
    publish(&app, &it.made, &it.author, project.id, 1)
        .await
        .assert_valid(&[]);
    // Hidden only for now, so it may come back.
    update!(hidden {
        withheld_at: Some(laravel::now())
    })
    .await?;

    app::services::presentations::pass_on(&it.author).await?;
    let left = now(&it.made).await?.draft.to_string();
    assert!(left.contains(&open.id.to_string()) && !left.contains(&private.id.to_string()));
    assert!(left.contains(&hidden.id.to_string()), "{left}");

    Ok(())
}

#[laravel::test]
async fn photos_go_with_their_collection_also_after_a_restore(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let deleted = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    let restored = photo_of(&it.author, Some(AgreedAccess::Public)).await?;
    published(&app, &it, &[deleted.id, restored.id]).await?;

    app::services::deletions::delete(&Dataset::find_or_fail(deleted.dataset_id).await?).await?;
    let stored = now(&it.made).await?.published.expect("still published").to_string();
    assert!(!stored.contains(&deleted.id.to_string()) && stored.contains(&restored.id.to_string()));

    // As the restore script does it: the row goes, and no code of the app runs.
    let id = restored.id;
    laravel::db::query!("DELETE FROM images WHERE id = {id}")
        .delete()
        .await?;
    app::services::presentations::forget_restored(Vec::new()).await?;
    let stored = now(&it.made).await?.published.expect("still published").to_string();
    assert!(!stored.contains(&restored.id.to_string()), "{stored}");

    Ok(())
}
