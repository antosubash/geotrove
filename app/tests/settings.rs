//! The settings, and the commands and the page that change them. What each setting does is tested where it is used.

mod support;

use app::services::large_files::PART_SIZE;
use app::settings::{self, AiAddress, AiModel, UploadLimit};
use laravel::db;
use laravel::feature;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::administrator;

/// Reads and writes the table that a real system uses.
fn stored() -> Application {
    app::testing::configure().with_env("FEATURE_STORE", "database").create()
}

#[laravel::test(app = stored)]
async fn a_change_takes_effect_without_a_restart(app: Application) {
    app.get("/register").await.assert_not_found();
    app.command("settings:set open_registration true")
        .await
        .assert_successful()
        .assert_error_output_contains("open_registration is now true.");
    app.get("/register").await.assert_ok();
    app.get("/login")
        .await
        .assert_inertia()
        .equals("registration_open", true);

    app.command("settings:set open_registration false")
        .await
        .assert_successful();
    app.get("/register").await.assert_not_found();
}

#[laravel::test(app = stored)]
async fn a_setting_can_go_back_to_its_default(app: Application) {
    app.command("settings:list").await.assert_output_contains("1000000000");
    app.command("settings:set upload_limit 2000").await.assert_successful();
    app.command("settings:set conversion_space 4000")
        .await
        .assert_successful();
    app.command("settings:list")
        .await
        .assert_output_contains("2000")
        .assert_output_contains("4000");

    app.command("settings:reset upload_limit").await.assert_successful();
    app.command("settings:reset conversion_space")
        .await
        .assert_successful()
        .assert_error_output_contains("conversion_space is not set again.");
    app.command("settings:list")
        .await
        .assert_output_contains("1000000000")
        .assert_output_missing("4000");
}

#[laravel::test(app = stored)]
async fn a_value_that_cannot_work_is_refused(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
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
        ("search_seconds", "0"),
        ("search_seconds", "61"),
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

async fn change(app: &Application, name: &str, value: Option<&str>) -> laravel::Result<TestResponse> {
    Ok(app
        .patch(format!("/admin/settings/{name}"))
        .acting_as(&administrator().await?)
        .json(json!({ "value": value }))
        .await)
}

/// Goes back to the default on the page.
async fn reset(app: &Application, name: &str) -> laravel::Result<TestResponse> {
    Ok(app
        .delete(format!("/admin/settings/{name}"))
        .acting_as(&administrator().await?)
        .json(json!({}))
        .await)
}

#[laravel::test(app = stored)]
async fn an_administrator_changes_a_setting_on_the_page(app: Application) -> laravel::Result<()> {
    app.get("/register").await.assert_not_found();
    change(&app, "open_registration", Some("true")).await?.assert_redirect();
    app.get("/register").await.assert_ok();

    for (value, shown) in [(Some("2000"), "2000"), (Some("+0050"), "50"), (None, "1000000000")] {
        match value {
            Some(_) => change(&app, "upload_limit", value).await?,
            None => reset(&app, "upload_limit").await?,
        }
        .assert_redirect();
        let page = app
            .get("/admin/settings")
            .acting_as(&administrator().await?)
            .await
            .text();
        assert!(page.contains(&format!("\"value\":\"{shown}\"")), "{page}");
    }

    Ok(())
}

#[laravel::test(app = stored)]
async fn an_administrator_says_whom_to_ask(app: Application) -> laravel::Result<()> {
    // A browser sends the lines of a form with `\r\n`.
    change(&app, "help_contact", Some("Write to us.\r\nOr visit room 12."))
        .await?
        .assert_redirect();
    let page = app.get("/help").await.text();
    assert!(page.contains("Write to us.\\nOr visit room 12."), "{page}");
    change(&app, "help_contact", Some(&"a".repeat(501)))
        .await?
        .assert_unprocessable();

    reset(&app, "help_contact").await?.assert_redirect();
    let page = app.get("/help").await.text();
    assert!(!page.contains("room 12"), "{page}");

    Ok(())
}

/// What the store holds, past the values that the test has read before.
async fn stored_value(name: &str) -> laravel::Result<Option<String>> {
    db::query!("SELECT value FROM features WHERE name = {name}")
        .scalar()
        .await
}

#[laravel::test(app = stored)]
async fn an_administrator_changes_or_turns_off_a_warning_on_the_page(app: Application) -> laravel::Result<()> {
    change(&app, "disk_warning", Some("25")).await?.assert_redirect();
    assert_eq!(stored_value("disk_warning").await?.as_deref(), Some("25"));
    change(&app, "disk_warning", Some("false")).await?.assert_redirect();
    assert_eq!(stored_value("disk_warning").await?.as_deref(), Some("false"));
    reset(&app, "disk_warning").await?.assert_redirect();
    // Showing the page stores the default again.
    app.get("/admin/settings")
        .acting_as(&administrator().await?)
        .await
        .assert_ok();
    assert_eq!(stored_value("disk_warning").await?.as_deref(), Some("10"));

    for (name, value, message) in [
        ("disk_warning", "0", "Enter a whole number above 0."),
        (
            "disk_warning",
            "100",
            "This value does not work: give a number of percent from 1 to 99.",
        ),
        ("backup_warning", "soon", "Enter a whole number above 0."),
    ] {
        change(&app, name, Some(value))
            .await?
            .assert_invalid_messages(&[("value", message)]);
    }
    // Only a warning can be off.
    change(&app, "upload_limit", Some("false"))
        .await?
        .assert_invalid(&["value"]);

    Ok(())
}

#[laravel::test(app = stored)]
async fn the_page_says_why_a_value_does_not_work(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    let number = "Enter a number above 0.";
    let too_large = format!(
        "This value does not work: give a number of bytes from 1 to {}.",
        10_000 * PART_SIZE
    );
    for (name, value, message) in [
        ("upload_limit", "0", number),
        ("upload_limit", "1 GB", number),
        ("upload_limit", "{", number),
        ("conversion_space", "0", number),
        ("storage_limit", "0", number),
        ("upload_limit", "9000000000000", &too_large),
        ("leftovers_days", "0", "Enter a whole number above 0."),
        (
            "leftovers_days",
            "3651",
            "This value does not work: give a number of days from 1 to 3650.",
        ),
    ] {
        change(&app, name, Some(value))
            .await?
            .assert_invalid_messages(&[("value", message)]);
    }
    change(&app, "open_registration", Some("invited"))
        .await?
        .assert_invalid(&["value"]);
    // Nobody opens registration by leaving something out.
    for value in [None, Some("")] {
        change(&app, "open_registration", value)
            .await?
            .assert_invalid(&["value"]);
    }
    change(&app, "no_such_setting", Some("1")).await?.assert_not_found();
    reset(&app, "no_such_setting").await?.assert_not_found();

    assert_eq!(UploadLimit::current().await?, UploadLimit::default());
    assert!(feature::active(settings::open_registration).await?);
    Ok(())
}

/// Whoever decides where email goes could reset the password of anyone and open their data.
#[laravel::test(app = stored)]
async fn the_page_neither_changes_nor_reveals_what_could_open_private_data(app: Application) -> laravel::Result<()> {
    // Every other setting stays closed, also one that someone adds later.
    let mut open: Vec<_> = feature::defined()
        .map(|setting| setting.name().to_owned())
        .filter(|name| settings::is_open_to_administrators(name))
        .collect();
    open.sort_unstable();
    assert_eq!(
        open,
        [
            "ai_requests_per_day",
            "backup_warning",
            "conversion_space",
            "conversion_warning",
            "default_language",
            "disk_warning",
            "help_contact",
            "institute_logo",
            "institute_name",
            "leftovers_days",
            "open_registration",
            "privacy_notice",
            "require_two_step",
            "storage_limit",
            "upload_limit"
        ]
    );

    // Found by name, to notice one that `is_secret` forgets.
    let secrets = || {
        feature::defined().filter(|setting| {
            ["_secret", "_password", "_key"]
                .iter()
                .any(|end| setting.name().ends_with(end))
        })
    };
    for setting in secrets() {
        settings::store(&setting, "open sesame").await?;
    }
    let before = feature::value(settings::mail_password).await?.expect("a password");
    for setting in feature::defined().filter(|setting| !settings::is_open_to_administrators(setting.name())) {
        let name = setting.name();
        change(
            &app,
            name,
            Some(r#"{"host": "mail.example.org", "from": "a@example.org"}"#),
        )
        .await?
        .assert_invalid(&["value"]);
        reset(&app, name).await?.assert_invalid(&["value"]);
    }
    let after = feature::value(settings::mail_password).await?.expect("a password");
    assert_eq!(after.reveal()?, before.reveal()?);
    assert!(feature::value(settings::mail_server).await?.is_none());

    let page = app
        .get("/admin/settings")
        .acting_as(&administrator().await?)
        .await
        .text();
    assert_eq!(page.matches("set, not shown").count(), secrets().count());
    assert!(!page.contains("open sesame") && !page.contains("encrypted"));

    Ok(())
}

#[test]
fn every_setting_is_described() {
    for setting in feature::defined() {
        assert!(settings::describe(setting.name()).is_some(), "{}", setting.name());
    }
}

/// The page translates these as they are, so the test of the translations does not see them.
#[test]
fn every_setting_has_a_german_title_and_description() {
    let german: serde_json::Value = serde_json::from_str(include_str!("../lang/de.json")).unwrap();
    for setting in laravel::feature::defined() {
        let name = setting.name();
        let description = settings::describe(name).unwrap();
        for text in [settings::title(name), description.to_owned()] {
            assert!(german.get(&text).is_some(), "{text}");
        }
    }
}

#[laravel::test]
async fn an_address_without_encryption_has_to_be_near(_app: Application) {
    for near in [
        "https://ai.example.org/v1",
        "http://localhost:11434/v1",
        "http://127.0.0.1:11434/v1",
        "http://[::1]:11434/v1",
        "http://ollama:11434/v1",
        "http://192.168.1.7/v1",
        "http://host.docker.internal:11434/v1",
    ] {
        assert!(AiAddress::try_from(near.to_owned()).is_ok(), "{near}");
    }
    for refused in [
        "",
        "ollama",
        "ftp://ollama/v1",
        "http://ai.example.org/v1",
        "http://8.8.8.8/v1",
        "https://user:password@ai.example.org/v1",
        "https://ai.example.org/v1?key=secret",
    ] {
        assert!(AiAddress::try_from(refused.to_owned()).is_err(), "{refused}");
    }
}

#[laravel::test]
async fn a_model_has_a_name_without_spaces(_app: Application) {
    assert!(AiModel::try_from("qwen3:8b".to_owned()).is_ok());
    for refused in ["", " ", "two words", "line\nbreak"] {
        assert!(AiModel::try_from(refused.to_owned()).is_err(), "{refused}");
    }
}
