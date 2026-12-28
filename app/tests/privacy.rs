//! The page that says which personal data the system holds.

mod support;

use app::settings::{self, PrivacyNotice};
use laravel::feature;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::administrator;

async fn write(app: &Application, text: &str) -> laravel::Result<TestResponse> {
    Ok(app
        .patch("/admin/settings/privacy_notice")
        .acting_as(&administrator().await?)
        .form([("value", text)])
        .await)
}

#[laravel::test]
async fn everyone_can_read_it_also_before_the_institute_has_written_one(app: Application) {
    app.get("/privacy")
        .await
        .assert_ok()
        .assert_inertia()
        .component("privacy")
        .equals("notice", ());
}

#[laravel::test]
async fn an_administrator_writes_what_guests_then_read(app: Application) -> laravel::Result<()> {
    write(&app, "  Ask Ada.\r\n\r\n<script>alert(1)</script> \n")
        .await?
        .assert_valid(&["value"]);

    let page = app.get("/privacy").await;
    page.assert_inertia()
        .equals("notice", "Ask Ada.\n\n<script>alert(1)</script>");
    // React writes a prop as text. The page that carries the props must not run them either.
    page.assert_dont_see("<script>alert(1)");

    // A text can look like another kind of setting.
    write(&app, "2030").await?.assert_valid(&["value"]);
    app.get("/privacy").await.assert_inertia().equals("notice", "2030");

    app.delete("/admin/settings/privacy_notice")
        .acting_as(&administrator().await?)
        .await;
    app.get("/privacy").await.assert_inertia().equals("notice", ());

    Ok(())
}

#[laravel::test]
async fn a_text_that_is_too_long_is_refused(app: Application) -> laravel::Result<()> {
    let longest = "ü".repeat(PrivacyNotice::LONGEST);
    write(&app, &longest).await?.assert_valid(&["value"]);
    write(&app, &format!("{longest}ü")).await?.assert_invalid(&["value"]);
    write(&app, "one\u{0}two").await?.assert_invalid(&["value"]);

    app.get("/privacy").await.assert_inertia().equals("notice", longest);

    Ok(())
}

#[laravel::test]
async fn the_list_on_the_server_shows_only_its_first_line(app: Application) -> laravel::Result<()> {
    let text = PrivacyNotice::try_from(format!("{}\nShe knows.", "Ask Ada. ".repeat(20))).expect("a text");
    feature::activate_with(settings::privacy_notice, text).await?;

    app.command("settings:list")
        .await
        .assert_successful()
        .assert_output_contains("Ask Ada. Ask Ad …")
        .assert_output_missing("She knows.");

    Ok(())
}
