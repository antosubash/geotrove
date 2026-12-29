//! The page that shows the attribute table of a vector file.
mod support;

use std::num::NonZeroU32;
use std::sync::Arc;

use app::models::{AccessLog, AgreedAccess, Dataset, DatasetVersion, User};
use app::services::large_files::LargeFiles;
use app::settings;
use arrow_array::{ArrayRef, Int64Array, RecordBatch};
use laravel::axum::http::Method;
use laravel::feature;
use laravel::model::update;
use laravel::testing::prelude::*;
use parquet::arrow::ArrowWriter;
use support::levels::open;
use support::{dataset_of, grant, people, raster, user, vector};

async fn cities(app: &Application, owner: &User) -> laravel::Result<DatasetVersion> {
    let (_dir, file) = vector::cities();
    vector::vector_version(app, &dataset_of(owner).await?, &file).await
}

#[laravel::test]
async fn the_dataset_page_leads_to_the_table(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let mut version = cities(&app, &ada).await?;
    let shown = async |dataset| app.get(format!("/datasets/{dataset}")).acting_as(&ada).await;
    shown(version.dataset_id)
        .await
        .assert_inertia()
        .equals("file.ready.has_table", true);

    app.get(format!("/versions/{}/rows", version.id))
        .acting_as(&ada)
        .await
        .assert_inertia()
        .component("datasets/rows")
        .equals("layers", json!(["places"]))
        .equals("table.fitting", 48)
        .equals("table.columns.0", json!({ "name": "name", "type": "text" }))
        .has_count("table.rows", 48);

    // From before tables were kept.
    let mut facts = version.meta.clone().expect("facts");
    facts["tables"] = json!(0);
    update!(version { meta: facts }).await?;
    shown(version.dataset_id)
        .await
        .assert_inertia()
        .equals("file.ready.has_table", false);

    let (_dir, file) = raster::elevation();
    let picture = raster::raster_version(&app, &dataset_of(&ada).await?, &file).await?;
    shown(picture.dataset_id)
        .await
        .assert_inertia()
        .equals("file.ready.has_table", false);
    let refused = app.get(format!("/versions/{}/rows", picture.id)).acting_as(&ada).await;
    assert_eq!(refused.status(), 422);

    Ok(())
}

#[laravel::test]
async fn an_address_leads_to_a_part_of_the_table(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let version = cities(&app, &ada).await?;
    for (query, rows, first_column) in [
        ("skip=40", 8, "name"),
        ("skip=48", 0, "name"),
        ("skip_columns=2", 48, "people"),
        // Addresses that someone changed by hand.
        ("skip=-1&layer=7&skip_columns=x", 48, "name"),
        ("skip=99999999999999999999999&layer=0", 48, "name"),
    ] {
        app.get(format!("/versions/{}/rows?{query}", version.id))
            .acting_as(&ada)
            .await
            .assert_inertia()
            .equals("layer", 1)
            .equals("table.columns.0.name", first_column)
            .has_count("table.rows", rows);
    }

    Ok(())
}

/// A browser reads numbers as fractions, which have 53 bits.
#[laravel::test]
async fn large_whole_numbers_stay_exact(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let version = cities(&app, &ada).await?;
    let numbers: ArrayRef = Arc::new(Int64Array::from(vec![
        9_007_199_254_740_991,
        9_007_199_254_740_993,
        i64::MIN,
    ]));
    let rows = RecordBatch::try_from_iter([("id", numbers)])?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("table.parquet");
    let mut writer = ArrowWriter::try_new(std::fs::File::create(&path)?, rows.schema(), None)?;
    writer.write(&rows)?;
    writer.close()?;
    let files = app.resolve::<LargeFiles>().await;
    files.store_file(&version.table_key(0), &path).await?;

    app.get(format!("/versions/{}/rows", version.id))
        .acting_as(&ada)
        .await
        .assert_inertia()
        .equals(
            "table.rows",
            json!([
                [9_007_199_254_740_991_i64],
                ["9007199254740993"],
                ["-9223372036854775808"]
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn the_owner_sees_who_looked(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let version = cities(&app, &ada).await?;
    let ben = user().await?;
    let address = format!("/versions/{}/rows", version.id);
    app.get(&address).acting_as(&ben).await.assert_not_found();
    let dataset = Dataset::find_or_fail(version.dataset_id).await?;
    grant(&dataset, &ben, None).await?;
    app.get(&address).acting_as(&ben).await.assert_ok();

    let written = AccessLog::query().get().await?;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].version_id, Some(version.id));

    Ok(())
}

/// Otherwise anyone could raise the limit by making more accounts.
#[laravel::test]
async fn accounts_that_are_not_confirmed_share_the_limit_of_guests(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let (_dir, file) = vector::cities();
    let version = vector::vector_version(&app, &people.dataset, &file).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    feature::activate_with(settings::questions_per_minute, NonZeroU32::new(2).expect("not zero")).await?;

    let address = format!("/versions/{}/rows", version.id);
    for answer in [200, 200, 429] {
        let new = User::factory().unverified().create().await?;
        assert_eq!(app.get(&address).acting_as(&new).await.status(), answer);
    }
    // Everyone else has a limit of their own.
    app.get(&address).acting_as(&user().await?).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn asking_only_for_the_headers_is_not_an_opening(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let version = cities(&app, &ada).await?;
    let dataset = Dataset::find_or_fail(version.dataset_id).await?;
    grant(&dataset, &ben, None).await?;
    let address = format!("/versions/{}/rows", version.id);
    app.request(Method::HEAD, &address).acting_as(&ben).await.assert_ok();
    assert_eq!(AccessLog::query().count().await?, 0);

    Ok(())
}
