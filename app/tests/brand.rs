//! The icons that browsers and phones show for the app.

use laravel::testing::prelude::*;

#[laravel::test]
async fn every_page_names_icons_that_exist(app: Application) {
    let page = app.get("/login").await;
    page.assert_ok();

    for (icon, content_type) in [
        ("/favicon.svg", "image/svg+xml"),
        ("/favicon.ico", "image/x-icon"),
        ("/apple-touch-icon.png", "image/png"),
    ] {
        page.assert_see_html(&format!("href=\"{icon}\""));
        app.get(icon)
            .await
            .assert_ok()
            .assert_header("content-type", content_type);
    }
}
