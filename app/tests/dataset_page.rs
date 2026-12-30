//! What the dataset pages are given to show.

mod support;

use app::models::{AgreedAccess, DatasetVersion, Kind, Status, User};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;
use support::{dataset_of, grant, in_days, run, store_derived, user, version_of};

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
        released_at: in_days(0).filter(|_| status == Status::Ready),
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
async fn the_list_has_pictures_and_says_what_everyone_sees(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut dataset = dataset_of(&owner).await?;
    let mut shown = version(&dataset, 1, Status::Ready, "a.tif").await?;
    version(&dataset, 2, Status::Failed, "b.tif").await?;
    let picture = format!("/versions/{}/picture", shown.id);

    let page = app.get("/datasets").acting_as(&owner).await;
    page.assert_inertia()
        .equals("datasets.0.kind", "raster")
        .equals("datasets.0.picture", picture)
        .equals("datasets.0.is_public", false);

    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    update!(shown {
        withdrawn_at: Some(laravel::now())
    })
    .await?;
    let page = app.get("/datasets").acting_as(&owner).await;
    page.assert_inertia()
        .equals("datasets.0.picture", None::<()>)
        .equals("datasets.0.is_public", true);

    Ok(())
}

#[laravel::test]
async fn the_list_says_what_is_wrong_with_a_file_and_only_the_owner_learns_of_work(
    app: Application,
) -> laravel::Result<()> {
    let owner = user().await?;
    let colleague = user().await?;
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &colleague, None).await?;
    let state = async |person: &User| {
        let page = app.get("/datasets").acting_as(person).await;
        page.assert_inertia().prop("datasets.0.state").cloned()
    };

    assert_eq!(state(&owner).await, Some(json!(null)));

    let mut ready = version(&dataset, 1, Status::Ready, "a.tif").await?;
    let mut newer = version(&dataset, 2, Status::Failed, "b.tif").await?;
    assert_eq!(state(&owner).await, Some(json!("failed")));
    assert_eq!(state(&colleague).await, Some(json!(null)));

    for (status, said) in [(Status::Converting, "converting"), (Status::Uploading, "uploading")] {
        update!(newer { status: status }).await?;
        assert_eq!(state(&owner).await, Some(json!(said)));
        assert_eq!(state(&colleague).await, Some(json!(null)));
    }

    newer.delete().await?;
    update!(ready {
        withdrawn_at: Some(laravel::now())
    })
    .await?;
    assert_eq!(state(&owner).await, Some(json!("withdrawn")));
    assert_eq!(state(&colleague).await, Some(json!("withdrawn")));

    // A corrected file that nobody has released takes no part in what others learn.
    let mut held = version(&dataset, 3, Status::Ready, "c.tif").await?;
    update!(held { released_at: None }).await?;
    assert_eq!(state(&colleague).await, Some(json!("withdrawn")));
    update!(ready { withdrawn_at: None }).await?;
    update!(held {
        withdrawn_at: Some(laravel::now())
    })
    .await?;
    assert_eq!(state(&owner).await, Some(json!(null)));
    assert_eq!(state(&colleague).await, Some(json!(null)));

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
        .equals("file.ready", None::<()>)
        .equals("uploads.latest", None::<()>);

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
        .equals("file.ready.id", ready.id.to_string())
        .equals("file.ready.name", "snow.tif")
        .equals("file.ready.size", "1.2 MB")
        .equals("uploads.latest.status", "failed")
        .equals("uploads.latest.name", "broken.tif")
        .equals("uploads.latest.reason", "This file has no coordinate system");

    let page = app.get(&url).acting_as(&colleague).await;
    page.assert_inertia()
        .equals("file.ready.id", ready.id.to_string())
        .equals("uploads.latest", None::<()>);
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
            .equals("file.ready", None::<()>)
            .equals("uploads.latest.status", name);
    }

    Ok(())
}

/// Where `elevation-float32.tif` lies.
const BOUNDS: [f64; 4] = [15.29, 48.22, 15.99, 48.69];

#[laravel::test]
async fn everyone_with_access_gets_what_a_map_of_a_vector_file_needs(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &colleague, None).await?;
    let mut ready = version_of(&dataset).await?;
    let layer = json!({
        "name": "countries", "geometry": "polygon", "fields": [], "too_small": 7, "skipped": 4,
        "source": {"crs": "EPSG:4326", "rows": 1, "columns": []},
    });
    let facts = json!({ "layers": [layer], "minzoom": 0, "maxzoom": 5, "complete_from": 3, "bounds": BOUNDS });
    update!(ready {
        kind: Kind::Vector,
        meta: facts
    })
    .await?;
    let url = format!("/datasets/{}", dataset.id);

    for person in [&owner, &colleague] {
        app.get(&url)
            .acting_as(person)
            .await
            .assert_inertia()
            .equals("file.map.version_id", ready.id.to_string())
            .equals("file.map.kind", "vector")
            .equals("file.map.bounds", BOUNDS)
            .equals("file.map.minzoom", 0)
            .equals("file.map.maxzoom", 5)
            .equals("file.map.range", None::<()>)
            .equals("file.map.ramp", false)
            .equals("file.map.layers.0.name", "countries")
            .equals("file.map.layers.0.geometry", "polygon")
            .equals("file.map.layers.0.too_small", 7)
            .equals("file.map.complete_from", 3);
    }

    // Only the owner learns that rows of their table are not on the map.
    for (person, skipped) in [(&owner, Some(4)), (&colleague, None)] {
        app.get(&url)
            .acting_as(person)
            .await
            .assert_inertia()
            .equals("file.map.layers.0.skipped", skipped);
    }

    Ok(())
}

#[laravel::test]
async fn a_raster_of_values_offers_its_range_and_a_colour_ramp(app: Application) -> laravel::Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("raster.tif");
    #[rustfmt::skip]
    run("gdal_translate", &[
        "-q", "-if", "GTiff", "-of", "COG", "-co", "TILING_SCHEME=GoogleMapsCompatible",
        "-co", "OVERVIEWS=IGNORE_EXISTING", "-co", "ADD_ALPHA=NO", "-a_nodata", "nan",
        "../tests/data/elevation-float32.tif", file.to_str().unwrap(),
    ]);
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut ready = version_of(&dataset).await?;
    let facts = json!({
        "bands": 1, "dtype": "float32", "nodata": "NaN", "alpha": false,
        "min": 150.0, "max": 1000.0, "minzoom": 9, "maxzoom": 11, "bounds": BOUNDS,
        "source": {"crs": "EPSG:4326", "bands": 1, "width": 600, "height": 360, "pixel_size": [0.00083, 0.00083]},
    });
    update!(ready { meta: facts }).await?;
    store_derived(&app, &ready, &file).await?;

    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("file.map.kind", "raster")
        .equals("file.map.range.min", 150.0)
        .equals("file.map.range.max", 1000.0)
        .equals("file.map.ramp", true)
        .has_count("file.map.layers", 0);

    Ok(())
}

#[laravel::test]
async fn there_is_no_map_without_a_ready_file_and_its_facts(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut only = version_of(&dataset).await?;
    let url = format!("/datasets/{}", dataset.id);

    // Ready, but with no facts: the page still works.
    let page = app.get(&url).acting_as(&owner).await;
    page.assert_inertia().equals("file.map", None::<()>);

    update!(only {
        status: Status::Converting
    })
    .await?;
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("file.map", None::<()>);

    Ok(())
}
