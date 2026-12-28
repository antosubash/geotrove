//! The page where people change their own name, email address and password.

mod support;

use app::http::handlers::account;
use app::http::handlers::auth::sessions;
use app::mail::{AddressChangeEmail, ConfirmNewAddressEmail};
use app::models::{Invitation, User};
use app::services::accounts::{self, Accounts};
use laravel::auth::social::Provider;
use laravel::auth::{ResetPasswordEmail, UserProvider};
use laravel::hash::{self, Password, PasswordHash};
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::user;

const NEW: &str = "ada@new.example";

/// Signs in with the form, as a browser does. `acting_as` would skip the checks of the session.
async fn sign_in(app: &Application, person: &User, remember: bool) -> TestResponse {
    let response = app
        .post("/login")
        .form([
            ("email", person.email.as_str()),
            ("password", "password"),
            ("remember", if remember { "true" } else { "false" }),
        ])
        .await;
    response.assert_redirect().assert_authenticated();
    response
}

async fn reaches_account(app: &Application, browser: &TestResponse) -> bool {
    app.get("/account").with_cookies_from(browser).await.status() == 200
}

async fn ask_for(app: &Application, person: &User, address: &str) -> TestResponse {
    app.put("/account/email")
        .form([("email", address), ("current_password", "password")])
        .acting_as(person)
        .await
}

/// What the person's row holds now: requests act as the copy that they are given.
async fn now(person: &User) -> laravel::Result<User> {
    User::find_or_fail(person.id).await
}

/// Someone whose only way in is the institute.
async fn institute_only() -> laravel::Result<User> {
    let mut person = user().await?;
    update!(person {
        provider: Provider::new("openid"),
        provider_id: "ada-1",
        password: None::<PasswordHash>,
    })
    .await?;

    Ok(person)
}

#[laravel::test]
async fn people_change_their_name(app: Application) -> laravel::Result<()> {
    let person = user().await?;

    app.patch("/account")
        .form([("name", "Ada Lovelace")])
        .acting_as(&person)
        .await
        .assert_redirect();
    assert_eq!(now(&person).await?.name, "Ada Lovelace");

    let long = "a".repeat(256);
    for wrong in ["", "a\0b", &long] {
        app.patch("/account")
            .form([("name", wrong)])
            .acting_as(&person)
            .await
            .assert_invalid(&["name"]);
    }
    assert_eq!(now(&person).await?.name, "Ada Lovelace");

    Ok(())
}

#[laravel::test]
async fn a_new_address_counts_once_it_is_confirmed(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = user().await?;
    create!(Invitation {
        email: &person.email,
        token_hash: "a".repeat(64),
        expires_at: laravel::now(),
        accepted_at: laravel::now(),
    })
    .await?;
    create!(Invitation {
        email: &person.email,
        token_hash: "b".repeat(64),
        expires_at: laravel::now().plus(7.days()),
    })
    .await?;

    ask_for(&app, &person, "Ada@New.Example").await.assert_redirect();

    let waiting = now(&person).await?;
    assert_eq!(waiting.email, person.email);
    assert_eq!(waiting.new_email.as_deref(), Some(NEW));
    app.get("/account")
        .acting_as(&waiting)
        .await
        .assert_ok()
        .assert_inertia()
        .component("account")
        .equals("new_email", NEW);

    let links = mail.queued::<ConfirmNewAddressEmail>();
    assert_eq!(links.len(), 1);
    assert!(links[0].has_to(NEW));
    let url = &links[0].mailable().url;
    app.get(url)
        .acting_as(&waiting)
        .await
        .assert_redirect_to_route(account::show, ())
        .assert_valid(&[]);

    let changed = now(&person).await?;
    assert_eq!(changed.email, NEW);
    assert!(changed.email_verified_at.is_some());
    assert_eq!(changed.new_email, None);
    // No invitation keeps the old address, used or not.
    assert_eq!(Invitation::query().count().await?, 0);

    // The link works once.
    app.get(url).acting_as(&changed).await.assert_invalid(&["link"]);

    Ok(())
}

#[laravel::test]
async fn the_old_address_is_told_about_the_new_one(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = user().await?;

    ask_for(&app, &person, NEW).await.assert_redirect();

    let told = mail.queued::<AddressChangeEmail>();
    assert_eq!(told.len(), 1);
    assert!(told[0].has_to(&person.email));
    assert!(told[0].html().is_some_and(|html| html.contains(NEW)));

    Ok(())
}

#[laravel::test]
async fn a_new_address_needs_the_password_and_must_be_free(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = user().await?;
    let other = user().await?;

    app.put("/account/email")
        .form([("email", NEW), ("current_password", "wrong")])
        .acting_as(&person)
        .await
        .assert_redirect()
        .assert_invalid_in("new_email", &["current_password"]);
    for taken in [&other.email, &other.email.to_uppercase(), "no address"] {
        ask_for(&app, &person, taken)
            .await
            .assert_invalid_in("new_email", &["email"]);
    }

    assert_eq!(now(&person).await?.new_email, None);
    assert!(mail.queued::<ConfirmNewAddressEmail>().is_empty());
    assert!(mail.queued::<AddressChangeEmail>().is_empty());

    Ok(())
}

#[laravel::test]
async fn only_the_link_to_the_latest_address_works(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = user().await?;
    ask_for(&app, &person, "first@new.example").await.assert_redirect();
    ask_for(&app, &person, NEW).await.assert_redirect();
    let urls: Vec<_> = mail
        .queued::<ConfirmNewAddressEmail>()
        .iter()
        .map(|email| email.mailable().url.clone())
        .collect();
    let forged = urls[1].replace("signature=", "signature=0");

    for wrong in [&urls[0], &forged] {
        app.get(wrong)
            .acting_as(&now(&person).await?)
            .await
            .assert_invalid(&["link"]);
    }
    // Someone else who opens it changes neither account.
    let other = user().await?;
    app.get(&urls[1]).acting_as(&other).await.assert_invalid(&["link"]);
    assert_eq!(now(&other).await?.email, other.email);
    assert_eq!(now(&person).await?.email, person.email);

    // A guest signs in first, and then comes back to the link.
    app.get(&urls[1]).await.assert_redirect_to_route(sessions::create, ());

    app.travel(61.minutes());
    app.get(&urls[1])
        .acting_as(&now(&person).await?)
        .await
        .assert_invalid(&["link"]);
    assert_eq!(now(&person).await?.email, person.email);

    Ok(())
}

#[laravel::test]
async fn a_cancelled_address_can_no_longer_be_confirmed(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = user().await?;
    ask_for(&app, &person, NEW).await.assert_redirect();
    let url = mail.queued::<ConfirmNewAddressEmail>()[0].mailable().url.clone();
    // A request that began before the person cancelled still acts as this copy.
    let before = now(&person).await?;

    app.delete("/account/email").acting_as(&before).await.assert_redirect();
    assert_eq!(now(&person).await?.new_email, None);

    app.get(&url).acting_as(&before).await.assert_invalid(&["link"]);
    assert_eq!(now(&person).await?.email, person.email);

    Ok(())
}

#[laravel::test]
async fn an_address_that_was_taken_meanwhile_is_refused(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = user().await?;
    ask_for(&app, &person, NEW).await.assert_redirect();
    let url = mail.queued::<ConfirmNewAddressEmail>()[0].mailable().url.clone();
    let waiting = now(&person).await?;
    let other = create!(User::factory() { email: NEW }).await?;

    app.get(&url).acting_as(&waiting).await.assert_invalid(&["link"]);

    assert_eq!(now(&other).await?.email, NEW);

    Ok(())
}

/// Whoever knew the old password may have asked for that address.
#[laravel::test]
async fn a_new_password_cancels_a_waiting_address(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (reset, changed, mut enabled) = (user().await?, user().await?, user().await?);
    for (person, address) in [
        (&reset, "a@new.example"),
        (&changed, "b@new.example"),
        (&enabled, "c@new.example"),
    ] {
        ask_for(&app, person, address).await.assert_redirect();
    }

    app.post("/forgot-password")
        .form([("email", reset.email.as_str())])
        .await
        .assert_redirect();
    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", reset.email.as_str()),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .await
        .assert_redirect_to_route(sessions::create, ());
    app.put("/account/password")
        .form([
            ("current_password", "password"),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .acting_as(&now(&changed).await?)
        .await
        .assert_redirect();
    enabled = now(&enabled).await?;
    accounts::disable(&enabled).await?;
    accounts::enable(&enabled).await?;

    for (person, link) in [&reset, &changed, &enabled]
        .into_iter()
        .zip(mail.queued::<ConfirmNewAddressEmail>())
    {
        let person = now(person).await?;
        assert_eq!(person.new_email, None);
        app.get(&link.mailable().url)
            .acting_as(&person)
            .await
            .assert_invalid(&["link"]);
        assert_eq!(now(&person).await?.email, person.email);
    }

    Ok(())
}

/// Each request here still acts as a copy of the account from before the other one.
#[laravel::test]
async fn an_address_asked_for_while_the_password_changes_does_not_stay(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let before = user().await?;
    let password = hash::make(&Password::from("correct-horse-battery")).await?;

    ask_for(&app, &before, NEW).await.assert_redirect();
    Accounts.update_password(&before, &password).await?;
    assert_eq!(now(&before).await?.new_email, None);
    let sent = mail.queued::<ConfirmNewAddressEmail>().len();

    ask_for(&app, &before, NEW)
        .await
        .assert_invalid_in("new_email", &["current_password"]);
    assert_eq!(now(&before).await?.new_email, None);
    assert_eq!(mail.queued::<ConfirmNewAddressEmail>().len(), sent);

    Ok(())
}

fn app_with_stored_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

#[laravel::test(app = app_with_stored_sessions)]
async fn a_new_password_ends_the_other_sessions(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let here = sign_in(&app, &person, false).await;
    let elsewhere = sign_in(&app, &person, false).await;
    let remembered = sign_in(&app, &person, true).await;
    let change = async |current: &str, repeated: &str| {
        app.put("/account/password")
            .form([
                ("current_password", current),
                ("password", "correct-horse-battery"),
                ("password_confirmation", repeated),
            ])
            .with_cookies_from(&here)
            .await
    };

    change("wrong", "correct-horse-battery")
        .await
        .assert_invalid_in("new_password", &["current_password"]);
    change("password", "another-horse")
        .await
        .assert_invalid_in("new_password", &["password"]);
    assert!(reaches_account(&app, &elsewhere).await);
    assert!(reaches_account(&app, &remembered).await);

    let changed = change("password", "correct-horse-battery").await;
    changed.assert_redirect().assert_valid(&[]);

    assert!(reaches_account(&app, &changed).await);
    assert!(!reaches_account(&app, &elsewhere).await);
    assert!(!reaches_account(&app, &remembered).await);
    app.post("/login")
        .form([("email", person.email.as_str()), ("password", "correct-horse-battery")])
        .await
        .assert_authenticated_as(&person);

    Ok(())
}

#[laravel::test]
async fn passwords_cannot_be_guessed_on_the_page(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let guess = async |address: &str| {
        app.put(address)
            .form([("email", NEW), ("current_password", "wrong")])
            .acting_as(&person)
            .await
    };

    for _ in 0..3 {
        guess("/account/email").await.assert_redirect();
        guess("/account/password").await.assert_redirect();
    }

    assert_eq!(guess("/account/email").await.status(), 429);
    assert_eq!(guess("/account/password").await.status(), 429);

    Ok(())
}

#[laravel::test]
async fn details_from_the_institute_stay_as_they_are(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = institute_only().await?;

    app.get("/account")
        .acting_as(&person)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("only_through_institute", true);

    app.patch("/account")
        .form([("name", "Someone Else")])
        .acting_as(&person)
        .await
        .assert_invalid(&["name"]);
    ask_for(&app, &person, NEW)
        .await
        .assert_invalid_in("new_email", &["current_password"]);
    app.put("/account/password")
        .form([
            ("current_password", ""),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .acting_as(&person)
        .await
        .assert_invalid_in("new_password", &["current_password"]);

    let after = now(&person).await?;
    assert_eq!(after.name, person.name);
    assert_eq!(after.new_email, None);
    assert!(after.password.is_none());
    assert!(mail.queued::<ConfirmNewAddressEmail>().is_empty());

    Ok(())
}

#[laravel::test]
async fn a_linked_account_with_a_password_can_change_its_details(app: Application) -> laravel::Result<()> {
    let mut person = user().await?;
    update!(person {
        provider: Provider::new("openid"),
        provider_id: "ada-1",
    })
    .await?;

    app.get("/account")
        .acting_as(&person)
        .await
        .assert_inertia()
        .equals("only_through_institute", false);
    app.patch("/account")
        .form([("name", "Ada Lovelace")])
        .acting_as(&person)
        .await
        .assert_valid(&[]);
    assert_eq!(now(&person).await?.name, "Ada Lovelace");

    Ok(())
}
