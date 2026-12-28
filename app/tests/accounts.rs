use app::http::handlers::auth::{sessions, verifications};
use app::http::handlers::datasets;
use app::models::User;
use app::settings;
use laravel::auth::{ResetPasswordEmail, VerificationEmail};
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{db, feature};

#[laravel::test]
async fn the_health_route_answers(app: Application) {
    app.get("/up").await.assert_ok();
}

#[laravel::test]
async fn the_welcome_page_renders(app: Application) {
    app.get("/").await.assert_ok().assert_inertia().component("Welcome");
}

#[laravel::test]
async fn a_new_account_must_confirm_its_email_first(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    let mail = mail::fake();

    app.post("/register")
        .form([
            ("name", "Ada Lovelace"),
            ("email", "Ada@Example.org"),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .await
        .assert_redirect_to_route(verifications::create, ())
        .assert_authenticated();

    let user = User::query()
        .filter(User::email.eq("ada@example.org"))
        .first_or_fail()
        .await?;
    assert!(user.email_verified_at.is_none());

    app.get("/datasets")
        .acting_as(&user)
        .await
        .assert_redirect_to_route(verifications::create, ());

    let emails = mail.queued::<VerificationEmail>();
    app.get(&emails[0].mailable().url)
        .acting_as(&user)
        .await
        .assert_redirect_to_route(datasets::index, ());

    let user = User::find_or_fail(user.id).await?;
    assert!(user.email_verified_at.is_some());
    app.get("/datasets").acting_as(&user).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_link_cannot_confirm_another_account(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = User::factory().unverified().create().await?;
    let other = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&owner).await.assert_redirect();
    let emails = mail.queued::<VerificationEmail>();

    app.get(&emails[0].mailable().url)
        .acting_as(&other)
        .await
        .assert_redirect_to_route(verifications::create, ());

    assert!(User::find_or_fail(other.id).await?.email_verified_at.is_none());
    assert!(User::find_or_fail(owner.id).await?.email_verified_at.is_none());

    Ok(())
}

#[laravel::test]
async fn an_expired_link_leads_back_to_the_notice(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await.assert_redirect();
    let emails = mail.queued::<VerificationEmail>();

    app.travel(2.hours());

    app.get(&emails[0].mailable().url)
        .acting_as(&user)
        .await
        .assert_redirect_to_route(verifications::create, ());
    assert!(User::find_or_fail(user.id).await?.email_verified_at.is_none());

    Ok(())
}

#[laravel::test]
async fn an_address_has_one_account_however_it_is_typed(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    create!(User::factory() { email: "ada@example.org" }).await?;

    app.post("/register")
        .form([
            ("name", "Someone Else"),
            ("email", "ADA@example.org"),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn people_can_sign_in_and_out(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { email: "ada@example.org", password: "password" }).await?;

    app.post("/login")
        .form([("email", "Ada@example.org"), ("password", "wrong")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    app.post("/login")
        .form([("email", "Ada@example.org"), ("password", "password")])
        .await
        .assert_redirect_to_route(datasets::index, ())
        .assert_authenticated_as(&user);

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn guests_are_sent_to_sign_in(app: Application) {
    app.get("/datasets")
        .await
        .assert_redirect_to_route(sessions::create, ());
}

#[laravel::test]
async fn a_forgotten_password_can_be_replaced(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();
    let emails = mail.queued::<ResetPasswordEmail>();
    let ResetPasswordEmail { url, token } = emails[0].mailable();
    let (path, _) = url.split_once('?').unwrap_or((url, ""));
    assert!(!path.contains(token.as_str()), "{path}");
    app.get(url)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ResetPassword")
        .equals("token", token.as_str())
        .equals("email", user.email.as_str());

    app.post("/reset-password")
        .form([
            ("token", emails[0].mailable().token.as_str()),
            ("email", user.email.as_str()),
            ("password", "a-new-password"),
            ("password_confirmation", "a-new-password"),
        ])
        .await
        .assert_redirect_to_route(sessions::create, ());

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "a-new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn the_page_for_a_new_password_needs_a_link(app: Application) {
    for url in [
        "/reset-password",
        "/reset-password?token=",
        "/reset-password?email=ada@example.org",
    ] {
        app.get(url).await.assert_not_found();
    }
}

#[laravel::test]
async fn the_shared_user_holds_no_secrets(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/datasets")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("auth.user.email", user.email.as_str())
        .missing("auth.user.password")
        .missing("auth.user.remember_token");

    Ok(())
}

#[laravel::test]
async fn losing_a_race_for_an_address_reads_like_any_taken_address(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    User::factory().create().await?;
    // A test runs in one transaction, so two requests cannot race here. This index makes the insert
    // fail in the same way: the form is fine, but the database refuses a second user.
    db::query!("CREATE UNIQUE INDEX only_one_user ON users ((true))")
        .statement()
        .await?;

    app.post("/register")
        .form([
            ("name", "Ada Lovelace"),
            ("email", "ada@example.org"),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

mod behind_a_web_server_with_https {
    use super::*;

    fn trusting(proxies: &str) -> Application {
        app::testing::configure()
            .with_envs([("TRUSTED_PROXIES", proxies)])
            .create()
    }

    async fn login_redirect(app: &Application) -> String {
        app.get("/datasets")
            .header("host", "gis.example.org")
            .header("x-forwarded-proto", "https")
            .header("x-forwarded-host", "evil.example.com")
            .await
            .header("location")
            .unwrap_or_default()
            .to_owned()
    }

    #[laravel::test]
    async fn links_use_https_but_never_a_forwarded_host() {
        assert_eq!(login_redirect(&trusting("*")).await, "https://gis.example.org/login");
    }

    #[laravel::test]
    async fn forwarded_headers_are_ignored_by_default() {
        assert_eq!(login_redirect(&trusting("")).await, "http://gis.example.org/login");
    }
}

#[laravel::test]
async fn a_name_that_cannot_be_stored_is_refused_politely(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    app.post("/register")
        .form([
            ("name", "Ada\0Lovelace"),
            ("email", "ada@example.org"),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .await
        .assert_invalid(&["name"])
        .assert_guest();

    Ok(())
}
