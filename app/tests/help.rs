//! The page that says what the platform is, how to get help and which version runs.

mod support;

use laravel::testing::prelude::*;
use support::user;

fn stored() -> Application {
    app::testing::configure().with_env("FEATURE_STORE", "database").create()
}

#[laravel::test(app = stored)]
async fn guests_and_people_read_the_help_page(app: Application) -> laravel::Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    app.get("/help")
        .await
        .assert_ok()
        .assert_inertia()
        .component("help")
        .equals("version", version)
        .equals("contact", None::<String>);
    app.get("/help").acting_as(&user().await?).await.assert_ok();

    Ok(())
}

#[laravel::test(app = stored)]
async fn the_institute_says_whom_to_ask(app: Application) {
    app.command("settings:set help_contact 'Write to <data@example.org>.'")
        .await
        .assert_successful();
    app.get("/help")
        .await
        .assert_inertia()
        .equals("contact", "Write to <data@example.org>.");

    // An empty text would leave a heading with nothing below it.
    app.command("settings:set help_contact ' '").await.assert_failed();
    let long = "a".repeat(501);
    app.command(&format!("settings:set help_contact {long}"))
        .await
        .assert_failed();
    // As people read it, not as it is stored.
    app.command("settings:list")
        .await
        .assert_output_contains("Write to <data@example.org>.")
        .assert_output_missing("\"Write to");
}
