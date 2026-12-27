//! The settings and the commands that change them. What each setting does is tested where it is used.

use app::services::large_files::PART_SIZE;
use app::settings::{self, UploadLimit};
use laravel::feature;
use laravel::testing::prelude::*;

/// Reads and writes the table that a real system uses.
fn stored() -> Application {
    app::testing::configure().with_env("FEATURE_STORE", "database").create()
}

#[laravel::test(app = stored)]
async fn a_change_takes_effect_without_a_restart(app: Application) {
    app.get("/register").await.assert_ok();
    app.command("settings:set open_registration false")
        .await
        .assert_successful()
        .assert_error_output_contains("open_registration is now false.");
    app.get("/register").await.assert_not_found();
    app.get("/login")
        .await
        .assert_inertia()
        .equals("registration_open", false);

    app.command("settings:set open_registration true")
        .await
        .assert_successful();
    app.get("/register").await.assert_ok();
}

#[laravel::test(app = stored)]
async fn a_setting_can_go_back_to_its_default(app: Application) {
    app.command("settings:list")
        .await
        .assert_output_contains("1000000000")
        .assert_output_contains("not set");
    app.command("settings:set upload_limit 2000").await.assert_successful();
    app.command("settings:set conversion_space 4000")
        .await
        .assert_successful();
    app.command("settings:list")
        .await
        .assert_output_contains("2000")
        .assert_output_contains("4000")
        .assert_output_missing("not set");

    app.command("settings:reset upload_limit").await.assert_successful();
    app.command("settings:reset conversion_space")
        .await
        .assert_successful()
        .assert_error_output_contains("conversion_space is not set again.");
    app.command("settings:list")
        .await
        .assert_output_contains("1000000000")
        .assert_output_contains("not set");
}

#[laravel::test(app = stored)]
async fn a_value_that_cannot_work_is_refused(app: Application) -> laravel::Result<()> {
    let most = 10_000 * PART_SIZE;
    app.command(&format!("settings:set upload_limit {most}"))
        .await
        .assert_successful();

    for (name, value) in [
        ("upload_limit", "0"),
        ("upload_limit", &(most + 1).to_string()),
        ("upload_limit", "1.5"),
        ("upload_limit", "'1 GB'"),
        ("upload_limit", "false"),
        ("conversion_space", "0"),
        ("open_registration", "invited"),
        ("open_registration", "1"),
    ] {
        app.command(&format!("settings:set {name} {value}"))
            .await
            .assert_exit_code(1)
            .assert_error_output_contains(name);
    }
    app.command("settings:set no_such_setting 1").await.assert_exit_code(1);
    app.command("settings:reset no_such_setting").await.assert_exit_code(1);

    assert_eq!(UploadLimit::current().await?.bytes(), most);
    assert!(feature::active(settings::open_registration).await?);
    Ok(())
}

#[test]
fn every_setting_is_described() {
    for setting in feature::defined() {
        assert!(settings::describe(setting.name()).is_some(), "{}", setting.name());
    }
}
