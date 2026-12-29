//! Warnings to administrators when something breaks.

mod support;

use app::mail::WarningEmail;
use app::models::{DatasetVersion, Status, User};
use app::settings::{self, FreePercent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{db, feature, mail};
use serde_json::Value;
use support::{DECOY, administrator, dataset_of, group_of, join, user, version_of};

/// An application whose scratch folder is on this machine's disk.
fn with_a_disk() -> Application {
    app::testing::configure()
        .with_env("SCRATCH_DIR", env!("CARGO_TARGET_TMPDIR"))
        .create()
}

async fn check(app: &Application) {
    app.command("health:check").await.assert_successful();
}

/// The kinds of the faults that go on, in their order.
async fn open() -> laravel::Result<Vec<String>> {
    let rows = db::query!("SELECT kind FROM warnings WHERE ended_at IS NULL ORDER BY kind")
        .select()
        .await?;

    rows.iter().map(|row| row.try_get("kind")).collect()
}

/// Turns off what would warn in every test that travels in time.
async fn quiet() -> laravel::Result<()> {
    feature::deactivate(settings::disk_warning).await?;
    feature::deactivate(settings::backup_warning).await
}

async fn disk_warning(percent: u64) -> laravel::Result<()> {
    let percent = FreePercent::try_from(percent).map_err(laravel::Error::msg)?;
    feature::activate_with(settings::disk_warning, percent).await
}

async fn backed_up(column: &str) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    let sql = match column {
        "succeeded" => db::query!("UPDATE monitoring SET backup_succeeded_at = {now}"),
        _ => db::query!("UPDATE monitoring SET backup_failed_at = {now}"),
    };
    sql.update().await?;

    Ok(())
}

#[laravel::test]
async fn a_nearly_full_disk_is_told_once_a_day_and_when_it_is_over() -> laravel::Result<()> {
    let app = with_a_disk();
    app.scope(async || {
        quiet().await?;
        let admin = administrator().await?;
        let mail = mail::fake();

        // No test machine has 99% of its disk free.
        disk_warning(99).await?;
        check(&app).await;
        check(&app).await;
        assert_eq!(open().await?, ["disk"]);
        mail.assert_queued_to::<WarningEmail>(admin.email.as_str());
        mail.assert_queued_times::<WarningEmail>(1);

        app.travel(23.hours());
        check(&app).await;
        mail.assert_queued_times::<WarningEmail>(1);
        app.travel(2.hours());
        check(&app).await;
        mail.assert_queued_times::<WarningEmail>(2);

        disk_warning(1).await?;
        check(&app).await;
        check(&app).await;
        assert!(open().await?.is_empty());
        // One more, to say that it is over.
        mail.assert_queued_times::<WarningEmail>(3);

        // It comes back the same day: administrators see it in the app, and get no email yet.
        disk_warning(99).await?;
        check(&app).await;
        disk_warning(1).await?;
        check(&app).await;
        mail.assert_queued_times::<WarningEmail>(3);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn only_working_administrators_get_the_email() -> laravel::Result<()> {
    let app = with_a_disk();
    app.scope(async || {
        quiet().await?;
        let admin = administrator().await?;
        // Each of these gets none: only one email goes out.
        user().await?;
        let mut disabled = administrator().await?;
        update!(disabled {
            disabled_at: laravel::now()
        })
        .await?;
        create!(User::factory().unverified() { is_admin: true }).await?;
        let mail = mail::fake();

        disk_warning(99).await?;
        check(&app).await;

        mail.assert_queued_times::<WarningEmail>(1);
        mail.assert_queued_to::<WarningEmail>(admin.email.as_str());

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_backup_that_is_missing_or_failed_is_a_warning(app: Application) -> laravel::Result<()> {
    feature::deactivate(settings::disk_warning).await?;

    // A new system has two days to make its first one.
    check(&app).await;
    assert!(open().await?.is_empty());
    app.travel(49.hours());
    check(&app).await;
    assert_eq!(open().await?, ["backup"]);

    backed_up("succeeded").await?;
    check(&app).await;
    assert!(open().await?.is_empty());

    app.travel(1.minutes());
    backed_up("failed").await?;
    check(&app).await;
    assert_eq!(open().await?, ["backup"]);

    app.travel(1.minutes());
    backed_up("succeeded").await?;
    check(&app).await;
    assert!(open().await?.is_empty());

    app.travel(49.hours());
    check(&app).await;
    assert_eq!(open().await?, ["backup"]);

    // Turned off, only a failed run counts.
    feature::deactivate(settings::backup_warning).await?;
    check(&app).await;
    assert!(open().await?.is_empty());

    Ok(())
}

async fn version_in(status: Status, reason: Option<&str>) -> laravel::Result<DatasetVersion> {
    let dataset = dataset_of(&user().await?).await?;
    let mut version = version_of(&dataset).await?;
    update!(version {
        status: status,
        failure_reason: reason.map(str::to_owned),
    })
    .await?;

    Ok(version)
}

#[laravel::test]
async fn a_conversion_that_takes_too_long_is_a_warning(app: Application) -> laravel::Result<()> {
    quiet().await?;
    let mut version = version_in(Status::Converting, None).await?;

    app.travel(23.hours());
    check(&app).await;
    assert!(open().await?.is_empty());
    app.travel(2.hours());
    check(&app).await;
    assert_eq!(open().await?, ["conversions_stuck"]);

    update!(version { status: Status::Ready }).await?;
    check(&app).await;
    assert!(open().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_conversion_that_the_server_failed_is_a_warning_for_a_day(app: Application) -> laravel::Result<()> {
    quiet().await?;
    // The file is to blame: nothing is broken.
    version_in(Status::Failed, Some("This file is damaged")).await?;
    check(&app).await;
    assert!(open().await?.is_empty());

    version_in(Status::Failed, None).await?;
    check(&app).await;
    assert_eq!(open().await?, ["conversions_failed"]);

    app.travel(25.hours());
    check(&app).await;
    assert!(open().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn administrators_see_the_warnings_in_the_app_and_nobody_else(app: Application) -> laravel::Result<()> {
    quiet().await?;
    let admin = administrator().await?;
    let person = user().await?;
    let mut version = version_in(Status::Failed, None).await?;
    update!(version {
        original_name: format!("{DECOY}.tif")
    })
    .await?;
    check(&app).await;

    let overview = app.get("/admin").acting_as(&admin).await;
    overview
        .assert_inertia()
        .equals("attention", 1)
        .has_count("warnings", 1)
        .equals("warnings.0.title", "Conversions fail")
        .equals("warnings.0.ended_at", Value::Null);
    overview.assert_dont_see(DECOY);
    app.get("/datasets")
        .acting_as(&person)
        .await
        .assert_inertia()
        .equals("attention", Value::Null);

    app.travel(25.hours());
    check(&app).await;
    let overview = app.get("/admin").acting_as(&admin).await;
    overview
        .assert_inertia()
        .equals("attention", 0)
        .has_count("warnings", 1);

    // What ended long ago is no news.
    app.travel(8.days());
    let overview = app.get("/admin").acting_as(&admin).await;
    overview.assert_inertia().has_count("warnings", 0);

    Ok(())
}

#[laravel::test]
async fn a_warning_that_is_turned_off_goes_without_saying_it_is_over(app: Application) -> laravel::Result<()> {
    quiet().await?;
    administrator().await?;
    let mail = mail::fake();
    version_in(Status::Converting, None).await?;
    app.travel(25.hours());
    check(&app).await;
    mail.assert_queued_times::<WarningEmail>(1);

    feature::deactivate(settings::conversion_warning).await?;
    check(&app).await;
    assert!(open().await?.is_empty());
    mail.assert_queued_times::<WarningEmail>(1);
    let left: Option<i64> = db::query!("SELECT count(*) FROM warnings").scalar().await?;
    assert_eq!(left, Some(0));

    Ok(())
}

#[laravel::test]
async fn a_raised_backup_limit_does_not_say_that_a_backup_finished(app: Application) -> laravel::Result<()> {
    feature::deactivate(settings::disk_warning).await?;
    administrator().await?;
    let mail = mail::fake();
    app.travel(49.hours());
    check(&app).await;
    mail.assert_queued_times::<WarningEmail>(1);

    app.command("settings:set backup_warning 200").await.assert_successful();
    check(&app).await;
    assert!(open().await?.is_empty());
    mail.assert_queued_times::<WarningEmail>(1);

    Ok(())
}

#[laravel::test]
async fn an_end_says_only_what_is_known(app: Application) -> laravel::Result<()> {
    quiet().await?;
    version_in(Status::Failed, None).await?;
    check(&app).await;
    app.travel(25.hours());
    check(&app).await;

    let message: Option<String> = db::query!("SELECT message FROM warnings WHERE ended_at IS NOT NULL")
        .scalar()
        .await?;
    assert_eq!(
        message.as_deref(),
        Some("No conversion or import has failed because of the server in the last 24 hours.")
    );

    Ok(())
}

#[laravel::test]
async fn a_limit_that_cannot_work_is_refused(app: Application) {
    for (setting, value) in [
        ("disk_warning", "0"),
        ("disk_warning", "100"),
        ("backup_warning", "0"),
        ("conversion_warning", "1000000000"),
    ] {
        app.command_args(["settings:set", setting, value])
            .await
            .assert_exit_code(1);
    }
    for (setting, value) in [("disk_warning", "25"), ("backup_warning", "false")] {
        app.command_args(["settings:set", setting, value])
            .await
            .assert_successful();
    }
}

/// Nothing new goes to everyone then, and nobody would know why.
#[laravel::test]
async fn a_review_that_nobody_can_do_is_told() -> laravel::Result<()> {
    let app = with_a_disk();
    app.scope(async || {
        quiet().await?;
        let admin = administrator().await?;
        let mail = mail::fake();
        check(&app).await;
        assert!(open().await?.is_empty());

        app.command("settings:set reviewers 'Data stewards'")
            .await
            .assert_successful();
        check(&app).await;
        assert_eq!(open().await?, ["reviewers"]);
        mail.assert_queued_to::<WarningEmail>(admin.email.as_str());

        // Administrators do not review.
        let mut group = group_of(&[&admin]).await?;
        update!(group { name: "Data stewards" }).await?;
        check(&app).await;
        assert_eq!(open().await?, ["reviewers"]);

        join(&group, &user().await?).await?;
        check(&app).await;
        assert!(open().await?.is_empty());

        Ok(())
    })
    .await
}
