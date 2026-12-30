//! The setting that makes people with a password use two-step sign-in.

mod support;

use app::http::handlers::two_step;
use app::models::User;
use app::services::tokens::{self, Holder};
use app::settings;
use laravel::auth::social::{self, Provider};
use laravel::auth::{ResetPasswordEmail, TwoFactorCredentials};
use laravel::feature;
use laravel::http::Method;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;
use support::{administrator, dataset_of, user};

/// All that is left to someone who has not set it up.
const SETUP: [&str; 22] = [
    "DELETE /account/two-step",
    "GET /account/two-step",
    "GET /confirm-password",
    // The map on other websites never looks at who asks, so everyone gets what a guest gets.
    "GET /embed/datasets/{dataset}",
    "GET /embed/presentations/{presentation}",
    "GET /embed/presentations/{presentation}/charts/{part}",
    "GET /embed/versions/{version}/raster/{z}/{x}/{y}",
    "GET /embed/versions/{version}/values/{longitude}/{latitude}",
    "GET /embed/versions/{version}/vector/{z}/{x}/{y}",
    // Where someone who is stuck reads whom to ask. It shows nothing about them.
    "GET /help",
    "GET /privacy",
    // They never look at who asks, so everyone gets what a guest gets.
    "GET /public/images.geojson",
    "GET /public/images/{image}/{size}",
    "GET /verify-email",
    "GET /verify-email/{id}/{hash}",
    "POST /account/two-step",
    "POST /account/two-step/confirm",
    "POST /account/two-step/recovery-codes",
    "POST /confirm-password",
    "POST /logout",
    "POST /verify-email",
    // Someone who has yet to set it up may need to read how, in their language.
    "PUT /language",
];

async fn require() -> laravel::Result<()> {
    feature::activate(settings::require_two_step).await
}

async fn set_up(person: &User) -> laravel::Result<()> {
    let credentials = TwoFactorCredentials::generate()?;
    let mut person = User::find_or_fail(person.id).await?;
    update!(person {
        two_factor: Some(&credentials)
    })
    .await?;
    Ok(())
}

#[laravel::test]
async fn only_the_pages_that_set_it_up_are_left(app: Application) -> laravel::Result<()> {
    require().await?;
    let person = user().await?;

    let mut open = Vec::new();
    for route in app.routes().iter() {
        // Tokens have a test of their own, and Laravel's workflows know no account.
        if route.uri == "/mcp" || route.uri.starts_with("/api/") || route.uri.starts_with("/_workflow/") {
            continue;
        }
        for method in route.methods.iter().filter(|method| *method != "HEAD") {
            // The fallback takes every method.
            let asked: Method = if method == "ANY" { "GET" } else { method }.parse().expect("a method");
            let response = app
                .request(asked, route.uri.replace(['{', '}'], ""))
                .acting_as(&person)
                .await;
            let is_sent_away = response.status().is_redirection()
                && response
                    .header("location")
                    .is_some_and(|to| to.ends_with("/account/two-step"));
            if !is_sent_away {
                open.push(format!("{method} {}", route.uri));
            }
        }
    }
    open.sort_unstable();
    assert_eq!(open, SETUP);

    // A script on a page that is still open gets an answer that it understands.
    app.get("/catalog")
        .header("accept", "application/json")
        .acting_as(&person)
        .await
        .assert_forbidden();

    Ok(())
}

/// Every route of the API and of the MCP server, so that a new group cannot forget it.
#[laravel::test]
async fn no_route_for_tokens_is_left(app: Application) -> laravel::Result<()> {
    require().await?;
    let token = tokens::issue(&user().await?, "Script", Holder::Script, true, 30).await?;

    for route in app.routes().iter() {
        if route.uri != "/mcp" && (!route.uri.starts_with("/api/") || route.uri == "/api/{fallback}") {
            continue;
        }
        for method in route.methods.iter().filter(|method| *method != "HEAD") {
            let response = app
                .request(method.parse().expect("a method"), route.uri.replace(['{', '}'], ""))
                .token(token.plain_text())
                .await;
            let name = format!("{method} {}", route.uri);
            assert_eq!(response.status(), 403, "{name}");
            assert!(
                response.text().contains("two-step sign-in"),
                "{name}: {}",
                response.text()
            );
        }
    }

    Ok(())
}

/// Linking an account whose address nobody had confirmed gives it a password that nobody knows.
#[laravel::test]
async fn a_password_that_nobody_knows_is_replaced_first(app: Application) -> laravel::Result<()> {
    support::institute::set_up(support::institute::openid()).await;
    let person = create!(User::factory() {
        email_verified_at: None
    })
    .await?;
    let profile = social::User::fake("ada-1").name("Ada").verified_email(&person.email);
    let _social = social::fake().with("openid", profile);
    app.get("/auth/openid/callback").await;
    require().await?;

    let browser = app.get("/auth/openid/callback").await;
    app.get("/account")
        .with_cookies_from(&browser)
        .await
        .assert_redirect_to_route(two_step::show, ());
    app.post("/logout").with_cookies_from(&browser).await.assert_guest();

    let mail = mail::fake();
    app.post("/forgot-password")
        .form([("email", person.email.as_str())])
        .await;
    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", person.email.as_str()),
            ("password", "correct-horse"),
            ("password_confirmation", "correct-horse"),
        ])
        .await;
    let person = User::find_or_fail(person.id).await?;
    app.post("/confirm-password")
        .acting_as(&person)
        .form([("password", "correct-horse")])
        .await
        .assert_valid(&["password"]);

    Ok(())
}

#[laravel::test]
async fn the_answer_says_nothing_about_a_dataset(app: Application) -> laravel::Result<()> {
    require().await?;
    let hidden = dataset_of(&user().await?).await?;
    let person = user().await?;

    for id in [hidden.id.to_string(), uuid_of_nothing()] {
        app.get(format!("/datasets/{id}"))
            .acting_as(&person)
            .await
            .assert_redirect_to_route(two_step::show, ());
    }

    Ok(())
}

fn uuid_of_nothing() -> String {
    "00000000-0000-7000-8000-000000000000".to_owned()
}

#[laravel::test]
async fn people_go_on_once_it_is_set_up(app: Application) -> laravel::Result<()> {
    require().await?;
    let person = user().await?;

    app.get("/account/two-step")
        .acting_as(&person)
        .password_confirmed()
        .await
        .assert_ok()
        .assert_inertia()
        .equals("is_required", true);
    app.get("/confirm-password")
        .acting_as(&person)
        .await
        .assert_inertia()
        .equals("sets_up_two_step", true);

    set_up(&person).await?;
    let person = User::find_or_fail(person.id).await?;
    app.get("/account").acting_as(&person).await.assert_ok();
    app.get("/account/two-step")
        .acting_as(&person)
        .password_confirmed()
        .await
        .assert_inertia()
        .equals("is_required", false);

    Ok(())
}

/// The codes come first, or they would stay unread.
#[laravel::test]
async fn people_come_back_to_where_they_were_going(app: Application) -> laravel::Result<()> {
    require().await?;
    let person = user().await?;
    let show = async |browser: &TestResponse| {
        let person = User::find_or_fail(person.id).await?;
        let page = app.get("/account/two-step").acting_as(&person).password_confirmed();
        Ok::<_, laravel::Error>(page.with_cookies_from(browser).await)
    };

    let led_away = app
        .get("/catalog?q=snow")
        .header("accept", "text/html")
        .acting_as(&person)
        .await;
    led_away.assert_redirect_to_route(two_step::show, ());
    // Another tab that waits for its file to be converted.
    let led_away = app
        .get("/datasets")
        .header("accept", "text/html")
        .header("x-inertia-partial-data", "version")
        .acting_as(&person)
        .with_cookies_from(&led_away)
        .await;
    // A picture on a page that is still open is not where someone was going.
    let browser = app
        .get("/images/1/small")
        .header("accept", "image/*")
        .acting_as(&person)
        .with_cookies_from(&led_away)
        .await;
    let setup = app
        .post("/account/two-step")
        .acting_as(&person)
        .password_confirmed()
        .with_cookies_from(&browser)
        .await;
    show(&setup).await?.assert_inertia().equals("wanted_page", ());

    let turned_on = app
        .post("/account/two-step/confirm")
        .acting_as(&person)
        .password_confirmed()
        .with_cookies_from(&setup)
        .form([("code", setup.two_factor_code())])
        .await;
    let shown = show(&turned_on).await?;
    shown
        .assert_inertia()
        .has("new_codes")
        .equals("wanted_page", laravel::url::to("/catalog?q=snow"));
    show(&shown).await?.assert_inertia().equals("wanted_page", ());

    Ok(())
}

/// A browser takes a link to `//example.org` for one to another site.
#[laravel::test]
async fn a_crafted_address_leads_to_no_other_site(app: Application) -> laravel::Result<()> {
    require().await?;
    let led_away = app
        .get("http://localhost//example.org/login")
        .header("accept", "text/html")
        .acting_as(&user().await?)
        .await;
    led_away.assert_redirect_to_route(two_step::show, ());
    let wanted = led_away.session(two_step::WANTED_PAGE).and_then(|page| page.as_str());
    assert_eq!(wanted, Some("http://localhost//example.org/login"));

    Ok(())
}

/// The scripts of a page that is still open tell the two apart by this.
#[laravel::test]
async fn an_open_page_can_ask_why_it_stopped(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let ask = || app.get("/datasets").header("accept", "application/json");

    ask().await.assert_unauthorized();
    ask().acting_as(&person).await.assert_ok();
    require().await?;
    ask().acting_as(&person).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn others_notice_nothing(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    app.get("/account").acting_as(&person).await.assert_ok();

    require().await?;
    app.get("/catalog").await.assert_ok();
    // The institute asks for a second step itself, if it wants one.
    let from_institute = create!(User::factory() {
        provider: Some(Provider::MICROSOFT),
        provider_id: Some("1"),
        password: None,
    })
    .await?;
    app.get("/account").acting_as(&from_institute).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn tokens_wait_until_it_is_set_up(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let dataset = dataset_of(&person).await?;
    let token = tokens::issue(&person, "Script", Holder::Script, true, 30).await?;
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let addresses = [
        "/api/datasets".to_owned(),
        format!("/api/datasets/{}", dataset.id),
        format!("/api/datasets/{}", uuid_of_nothing()),
    ];

    require().await?;
    let mut answers = Vec::new();
    for address in &addresses {
        let response = app.get(address).token(token.plain_text()).await;
        response.assert_forbidden();
        answers.push(response.text());
    }
    assert!(answers[0].contains("two-step sign-in"), "{}", answers[0]);
    assert!(answers.iter().all(|answer| *answer == answers[0]), "{answers:?}");
    app.post("/mcp")
        .token(token.plain_text())
        .json(list.clone())
        .await
        .assert_forbidden();
    // Guests still get what is public, and a bad token is still a bad one.
    app.get("/api/datasets").await.assert_ok();
    app.get("/api/datasets")
        .token("geotrove_unknown")
        .await
        .assert_unauthorized();

    set_up(&person).await?;
    app.get(&addresses[1]).token(token.plain_text()).await.assert_ok();
    app.post("/mcp")
        .token(token.plain_text())
        .json(list)
        .header("accept", "application/json, text/event-stream")
        .await
        .assert_ok();

    Ok(())
}

/// Otherwise nobody might be left who can turn it off.
#[laravel::test]
async fn an_administrator_sets_it_up_before_asking_it_of_others(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let person = user().await?;
    let is_required = async || app.get("/account").acting_as(&person).await.status() != 200;
    let turn = async |admin: &User, on: &str| {
        app.patch("/admin/settings/require_two_step")
            .acting_as(admin)
            .json(json!({ "value": on }))
            .await
    };

    turn(&admin, "true").await.assert_invalid(&["value"]);
    assert!(!is_required().await);

    set_up(&admin).await?;
    let admin = User::find_or_fail(admin.id).await?;
    turn(&admin, "true").await.assert_redirect();
    assert!(is_required().await);
    app.get("/admin/settings").acting_as(&admin).await.assert_ok();

    turn(&admin, "false").await.assert_redirect();
    assert!(!is_required().await);

    Ok(())
}

/// Also when it was turned on from the server, or the last administrator lost their phone.
#[laravel::test]
async fn the_last_administrator_finds_the_way_back(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    set_up(&admin).await?;
    app.command("settings:set require_two_step true")
        .await
        .assert_successful();
    app.command(&format!("accounts:two-step-off {}", admin.email))
        .await
        .assert_successful();

    let admin = User::find_or_fail(admin.id).await?;
    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_redirect_to_route(two_step::show, ());
    app.post("/account/two-step")
        .acting_as(&admin)
        .password_confirmed()
        .await
        .assert_redirect_to_route(two_step::show, ());

    app.command("settings:reset require_two_step").await.assert_successful();
    app.get("/admin/settings").acting_as(&admin).await.assert_ok();

    Ok(())
}
