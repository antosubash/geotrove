//! What the dataset pages are given to show.

mod support;

use app::models::{DatasetVersion, Kind, Status, User};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use support::{dataset_of, grant, user, version_of};

async fn version(
    dataset: &app::models::Dataset,
    number: i32,
    status: Status,
    name: &str,
) -> laravel::Result<DatasetVersion> {
    create!(DatasetVersion {
        dataset_id: dataset.id,
        number: number,
        kind: Kind::Raster,
        status: status,
        original_key: "originals/test",
        original_name: name,
        size_bytes: 1_200_000,
    })
    .await
}

#[laravel::test]
async fn only_confirmed_accounts_get_the_form_for_a_new_dataset(app: Application) -> laravel::Result<()> {
    let unverified = User::factory().unverified().create().await?;

    app.get("/datasets/create").await.assert_redirect_to("/login");
    app.get("/datasets/create")
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.get("/datasets/create")
        .acting_as(&user().await?)
        .await
        .assert_inertia()
        .component("datasets/create");

    Ok(())
}

#[laravel::test]
async fn the_list_says_whose_each_dataset_is(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &colleague, None).await?;

    app.get("/datasets")
        .acting_as(&colleague)
        .await
        .assert_inertia()
        .equals("datasets.0.owner", owner.name.as_str())
        .equals("datasets.0.is_owner", false);

    Ok(())
}

#[laravel::test]
async fn a_dataset_without_a_file_has_nothing_to_download(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let url = format!("/datasets/{}", dataset_of(&owner).await?.id);

    app.get(url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("file", None::<()>)
        .equals("latest", None::<()>);

    Ok(())
}

#[laravel::test]
async fn everyone_with_access_gets_the_newest_ready_file_and_only_the_owner_its_state(
    app: Application,
) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &colleague, None).await?;
    version(&dataset, 1, Status::Ready, "old.tif").await?;
    let ready = version(&dataset, 2, Status::Ready, "snow.tif").await?;
    let mut newest = version(&dataset, 3, Status::Failed, "broken.tif").await?;
    update!(newest {
        failure_reason: Some("This file has no coordinate system".to_owned())
    })
    .await?;
    let url = format!("/datasets/{}", dataset.id);

    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("file.id", ready.id.to_string())
        .equals("file.name", "snow.tif")
        .equals("file.size", "1.2 MB")
        .equals("latest.status", "failed")
        .equals("latest.name", "broken.tif")
        .equals("latest.reason", "This file has no coordinate system");

    let page = app.get(&url).acting_as(&colleague).await;
    page.assert_inertia()
        .equals("file.id", ready.id.to_string())
        .equals("latest", None::<()>);
    assert!(!page.text().contains("broken.tif"));
    assert!(!page.text().contains("coordinate system"));

    Ok(())
}

#[laravel::test]
async fn a_file_that_is_not_ready_is_not_offered(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut only = version_of(&dataset).await?;
    let url = format!("/datasets/{}", dataset.id);

    for (status, name) in [
        (Status::Uploading, "uploading"),
        (Status::Converting, "converting"),
        (Status::Failed, "failed"),
    ] {
        update!(only { status: status }).await?;
        app.get(&url)
            .acting_as(&owner)
            .await
            .assert_inertia()
            .equals("file", None::<()>)
            .equals("latest.status", name);
    }

    Ok(())
}
