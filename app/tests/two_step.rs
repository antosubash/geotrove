//! Two-step sign-in: turning it on and off, and that no way in goes around it.

mod support;

use app::http::handlers::auth::{sessions, two_step_challenges};
use app::http::handlers::{account, datasets, invitations, two_step};
use app::mail::InvitationEmail;
use app::models::{Grant, Invitation, User};
use app::services::accounts::{self, Accounts};
use laravel::auth::social::{self, Provider};
use laravel::auth::{
    ResetPasswordEmail, TwoFactorAuthenticatable, TwoFactorCredentials, TwoFactorUpdate, UserProvider,
};
use laravel::db::values;
use laravel::hash::PasswordHash;
use laravel::mail::{self, MailFake};
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::institute::{openid, set_up};
use support::{dataset_of, user};

/// Someone who has turned it on.
async fn careful() -> laravel::Result<(User, TwoFactorCredentials)> {
    let credentials = TwoFactorCredentials::generate()?;
    let person = create!(User::factory() {
        two_factor: &credentials
    })
    .await?;

    Ok((person, credentials))
}

async fn log_in(app: &Application, person: &User, password: &str, remember: bool) -> TestResponse {
    app.post("/login")
        .form([
            ("email", person.email.as_str()),
            ("password", password),
            ("remember", if remember { "true" } else { "false" }),
        ])
        .await
}

async fn enter(app: &Application, browser: &TestResponse, code: &str) -> TestResponse {
    app.post("/login/code")
        .with_cookies_from(browser)
        .form([("code", code)])
        .await
}

fn assert_asked(response: &TestResponse) {
    response
        .assert_redirect_to_route(two_step_challenges::create, ())
        .assert_guest();
}

async fn reaches_account(app: &Application, browser: &TestResponse) -> bool {
    app.get("/account").with_cookies_from(browser).await.status() == 200
}

async fn now(person: &User) -> laravel::Result<User> {
    User::find_or_fail(person.id).await
}

/// Sends something to the page with a password that was just confirmed.
async fn page(app: &Application, person: &User, from: Option<&TestResponse>) -> TestResponse {
    let request = app.get("/account/two-step").acting_as(person).password_confirmed();
    match from {
        Some(browser) => request.with_cookies_from(browser).await,
        None => request.await,
    }
}

fn app_with_stored_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

#[laravel::test]
async fn people_turn_it_on_with_a_first_code(app: Application) -> laravel::Result<()> {
    let person = user().await?;

    let setup = app
        .post("/account/two-step")
        .acting_as(&person)
        .password_confirmed()
        .await;
    setup.assert_redirect_to_route(two_step::show, ());
    page(&app, &person, Some(&setup))
        .await
        .assert_inertia()
        .component("two-step")
        .equals("on", false)
        .has("setup.key")
        .has("setup.qr_code")
        .has("setup.url");
    // The link opens the authenticator app on a phone, which cannot scan its own screen.
    page(&app, &person, Some(&setup)).await.assert_see("otpauth:");
    let confirm = async |code: String| {
        app.post("/account/two-step/confirm")
            .acting_as(&person)
            .password_confirmed()
            .with_cookies_from(&setup)
            .form([("code", code)])
            .await
    };

    confirm("12345".into()).await.assert_invalid(&["code"]);
    assert!(!now(&person).await?.has_two_factor());

    let on = confirm(setup.two_factor_code()).await;
    on.assert_redirect_to_route(two_step::show, ()).assert_valid(&["code"]);
    let person = now(&person).await?;
    assert!(person.has_two_factor());

    // The recovery codes are on this page, and on no later one.
    let shown = page(&app, &person, Some(&on)).await;
    shown
        .assert_inertia()
        .equals("on", true)
        .equals("codes_left", 8)
        .has_count("new_codes", 8);
    page(&app, &person, Some(&shown))
        .await
        .assert_inertia()
        .equals("codes_left", 8)
        .equals("new_codes", ());

    assert_asked(&log_in(&app, &person, "password", false).await);

    Ok(())
}

#[laravel::test]
async fn signing_in_asks_for_a_code(app: Application) -> laravel::Result<()> {
    let (person, credentials) = careful().await?;

    let asked = log_in(&app, &person, "password", false).await;
    assert_asked(&asked);
    app.get("/login/code")
        .with_cookies_from(&asked)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/TwoStepChallenge");
    app.get("/datasets")
        .with_cookies_from(&asked)
        .await
        .assert_redirect_to_route(sessions::create, ());

    enter(&app, &asked, "wrong")
        .await
        .assert_invalid(&["code"])
        .assert_guest();
    let code = credentials.current_code();
    enter(&app, &asked, &code)
        .await
        .assert_redirect_to_route(datasets::index, ())
        .assert_authenticated_as(&person);

    // Someone who read it over their shoulder cannot use it again.
    let again = log_in(&app, &person, "password", false).await;
    enter(&app, &again, &code)
        .await
        .assert_invalid(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_recovery_code_works_once(app: Application) -> laravel::Result<()> {
    let (person, credentials) = careful().await?;
    let code = &credentials.recovery_codes()[3];

    let first = log_in(&app, &person, "password", false).await;
    enter(&app, &first, code).await.assert_authenticated_as(&person);

    let second = log_in(&app, &person, "password", false).await;
    enter(&app, &second, code)
        .await
        .assert_invalid(&["code"])
        .assert_guest();
    page(&app, &now(&person).await?, None)
        .await
        .assert_inertia()
        .equals("codes_left", 7);

    Ok(())
}

/// Two requests that read the account at the same time.
#[laravel::test]
async fn a_code_that_another_request_has_used_is_refused(_app: Application) -> laravel::Result<()> {
    let (person, first) = careful().await?;
    let second = TwoFactorCredentials::generate()?;
    let store = async |credentials| {
        Accounts
            .update_two_factor(&person, TwoFactorUpdate::Store(credentials))
            .await
    };

    assert!(store(&second).await?.is_some());
    assert!(store(&first).await?.is_none());
    assert!(now(&person).await?.two_factor.is_some_and(|stored| *stored == second));

    Ok(())
}

#[laravel::test]
async fn the_institute_is_no_way_around_the_code(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let (person, credentials) = careful().await?;
    let sign_in = async || {
        let profile = social::User::fake("ada-1").name("Ada").verified_email(&person.email);
        let _social = social::fake().with("openid", profile);
        app.get("/auth/openid/callback").await
    };

    // The first sign-in links the accounts, the second finds the link.
    assert_asked(&sign_in().await);
    let asked = sign_in().await;
    assert_asked(&asked);
    enter(&app, &asked, &credentials.current_code())
        .await
        .assert_authenticated_as(&person);

    Ok(())
}

/// The link that the person gets, and the token in it.
async fn invite(app: &Application, mail: &MailFake, person: &User) -> laravel::Result<(String, String)> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    app.post(format!("/datasets/{}/invitations", dataset.id))
        .form([("email", person.email.as_str())])
        .acting_as(&owner)
        .await
        .assert_redirect();
    let url = mail.queued::<InvitationEmail>()[0].mailable().url.clone();
    let token = url.split_once("token=").expect("the link holds the token").1.to_owned();

    Ok((url, token))
}

#[laravel::test]
async fn an_invitation_is_no_way_around_the_code(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (person, credentials) = careful().await?;
    let (url, token) = invite(&app, &mail, &person).await?;

    let asked = app
        .post("/invitations")
        .form([("token", token.as_str()), ("password", "password")])
        .await;
    assert_asked(&asked);
    assert_eq!(Grant::query().count().await?, 0);

    // Then the page of the invitation comes back, now for someone who is signed in.
    let entered = enter(&app, &asked, &credentials.current_code()).await;
    entered
        .assert_redirect_to_route(invitations::show, [("token", token.as_str())])
        .assert_authenticated_as(&person);
    app.get(&url)
        .with_cookies_from(&entered)
        .await
        .assert_inertia()
        .equals("step", "accept");

    Ok(())
}

#[laravel::test]
async fn a_new_password_is_no_way_around_the_code(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (person, _) = careful().await?;
    app.post("/forgot-password")
        .form([("email", person.email.as_str())])
        .await
        .assert_redirect();
    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", person.email.as_str()),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .await
        .assert_redirect_to_route(sessions::create, ())
        .assert_guest();

    assert_asked(&log_in(&app, &person, "correct-horse-battery", false).await);

    Ok(())
}

#[laravel::test]
async fn a_disabled_account_cannot_finish_signing_in(app: Application) -> laravel::Result<()> {
    let (person, credentials) = careful().await?;
    let asked = log_in(&app, &person, "password", false).await;
    assert_asked(&asked);

    accounts::disable(&person).await?;

    enter(&app, &asked, &credentials.current_code())
        .await
        .assert_redirect_to_route(sessions::create, ())
        .assert_guest();
    // Nor someone whose request had already read the account.
    let changed = Accounts
        .update_two_factor(&person, TwoFactorUpdate::Store(&credentials))
        .await?;
    assert!(changed.is_none());

    Ok(())
}

#[laravel::test(app = app_with_stored_sessions)]
async fn turning_it_on_or_off_ends_the_other_sessions(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let here = log_in(&app, &person, "password", false).await;
    let elsewhere = log_in(&app, &person, "password", false).await;
    let remembered = log_in(&app, &person, "password", true).await;
    let here = app
        .post("/confirm-password")
        .form([("password", "password")])
        .with_cookies_from(&here)
        .await;
    here.assert_redirect_to_route(account::show, ())
        .assert_valid(&["password"]);

    let setup = app.post("/account/two-step").with_cookies_from(&here).await;
    let on = app
        .post("/account/two-step/confirm")
        .with_cookies_from(&setup)
        .form([("code", setup.two_factor_code())])
        .await;
    on.assert_valid(&["code"]);
    assert!(reaches_account(&app, &on).await);
    assert!(!reaches_account(&app, &elsewhere).await);
    assert!(!reaches_account(&app, &remembered).await);

    let codes = now(&person).await?.two_factor.expect("it is on");
    let asked = log_in(&app, &person, "password", true).await;
    let elsewhere = enter(&app, &asked, &codes.recovery_codes()[0]).await;
    assert!(reaches_account(&app, &elsewhere).await);
    let off = app.delete("/account/two-step").with_cookies_from(&on).await;
    off.assert_redirect_to_route(two_step::show, ());
    assert!(!now(&person).await?.has_two_factor());
    assert!(reaches_account(&app, &off).await);
    assert!(!reaches_account(&app, &elsewhere).await);
    // Browsers from before it was turned on stay signed out too.
    assert!(!reaches_account(&app, &remembered).await);

    Ok(())
}

#[laravel::test]
async fn a_setup_can_be_cancelled_and_codes_renewed(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let setup = app
        .post("/account/two-step")
        .acting_as(&person)
        .password_confirmed()
        .await;
    let cancelled = app
        .delete("/account/two-step")
        .acting_as(&person)
        .password_confirmed()
        .with_cookies_from(&setup)
        .await;
    page(&app, &person, Some(&cancelled))
        .await
        .assert_inertia()
        .equals("on", false)
        .equals("setup", ());

    let (person, before) = careful().await?;
    let renewed = app
        .post("/account/two-step/recovery-codes")
        .acting_as(&person)
        .password_confirmed()
        .await;
    page(&app, &now(&person).await?, Some(&renewed))
        .await
        .assert_inertia()
        .has_count("new_codes", 8);
    let asked = log_in(&app, &person, "password", false).await;
    enter(&app, &asked, &before.recovery_codes()[0])
        .await
        .assert_invalid(&["code"]);

    Ok(())
}

#[laravel::test]
async fn people_without_a_password_are_sent_to_the_account_page(app: Application) -> laravel::Result<()> {
    let mut person = user().await?;
    app.get("/confirm-password").acting_as(&person).await.assert_ok();
    update!(person {
        provider: Provider::new("openid"),
        provider_id: "ada-1",
        password: None::<PasswordHash>,
    })
    .await?;

    app.get("/confirm-password")
        .acting_as(&person)
        .await
        .assert_redirect_to_route(account::show, ());

    Ok(())
}

#[laravel::test]
async fn nobody_else_learns_that_it_is_on(app: Application) -> laravel::Result<()> {
    let (person, _) = careful().await?;

    app.get("/account")
        .acting_as(&person)
        .await
        .assert_inertia()
        .equals("two_step", true)
        .missing("auth.user.two_factor");
    // Without the password, the answer is the same as for everyone.
    log_in(&app, &person, "wrong", false).await.assert_invalid(&["email"]);

    Ok(())
}

#[laravel::test(app = app_with_stored_sessions)]
async fn the_server_helps_someone_who_lost_phone_and_codes(app: Application) -> laravel::Result<()> {
    let (person, credentials) = careful().await?;
    let asked = log_in(&app, &person, "password", true).await;
    let browser = enter(&app, &asked, &credentials.current_code()).await;
    assert!(reaches_account(&app, &browser).await);

    app.command(&format!("accounts:two-step-off {}", person.email.to_uppercase()))
        .await
        .assert_successful();

    assert!(!reaches_account(&app, &browser).await);
    log_in(&app, &person, "password", false)
        .await
        .assert_authenticated_as(&person);
    app.command("accounts:two-step-off").await.assert_failed();
    for wrong in [person.email.as_str(), "nobody@example.org"] {
        app.command(&format!("accounts:two-step-off {wrong}"))
            .await
            .assert_failed();
    }

    Ok(())
}

/// As after a restore with another APP_KEY.
#[laravel::test]
async fn the_server_helps_when_the_codes_cannot_be_read(app: Application) -> laravel::Result<()> {
    let people = [careful().await?.0, careful().await?.0];
    User::query()
        .update_values(values! { "two_factor": "written with another key" })
        .await?;
    assert!(now(&people[0]).await.is_err());

    app.command(&format!("accounts:two-step-off {}", people[0].email))
        .await
        .assert_successful();
    assert!(!now(&people[0]).await?.has_two_factor());
    assert!(now(&people[1]).await.is_err());

    app.command("accounts:two-step-off --all").await.assert_successful();
    log_in(&app, &people[1], "password", false)
        .await
        .assert_authenticated_as(&people[1]);

    Ok(())
}

/// Someone began to accept an invitation, left, and later signs in at the same browser.
#[laravel::test]
async fn an_ended_invitation_does_not_get_in_the_way(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (person, credentials) = careful().await?;
    let (_, token) = invite(&app, &mail, &person).await?;
    let asked = app
        .post("/invitations")
        .form([("token", token.as_str()), ("password", "password")])
        .await;
    assert_asked(&asked);

    Invitation::query().delete().await?;

    enter(&app, &asked, &credentials.current_code())
        .await
        .assert_redirect_to_route(datasets::index, ());

    Ok(())
}
