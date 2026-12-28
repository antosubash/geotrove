//! Closing an account, and what stays afterwards.

mod support;

use app::http::handlers::account;
use app::http::handlers::auth::sessions;
use app::models::{AccessLog, Grant, Invitation, ProjectAccess, User};
use app::services::accounts;
use laravel::auth::PersonalAccessToken;
use laravel::auth::social::Provider;
use laravel::hash::PasswordHash;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::{dataset_of, grant, project_of, user};

fn app_with_stored_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

async fn log_in(app: &Application, person: &User) -> TestResponse {
    app.post("/login")
        .form([
            ("email", person.email.as_str()),
            ("password", "password"),
            ("remember", "true"),
        ])
        .await
}

async fn close(app: &Application, person: &User, field: &str, value: &str) -> TestResponse {
    app.delete("/account").form([(field, value)]).acting_as(person).await
}

async fn invited(person: &User) -> laravel::Result<()> {
    create!(Invitation {
        email: &person.email,
        token_hash: "a".repeat(64),
        expires_at: laravel::now().plus(1.days()),
    })
    .await?;

    Ok(())
}

async fn is_open(person: &User) -> laravel::Result<bool> {
    User::query().filter(User::id.eq(person.id)).exists().await
}

#[laravel::test(app = app_with_stored_sessions)]
async fn a_closed_account_has_no_way_in_and_no_access(app: Application) -> laravel::Result<()> {
    let (person, owner) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &person, None).await?;
    let token = PersonalAccessToken::create(&person, "script").await?;
    invited(&person).await?;
    let (here, elsewhere) = (log_in(&app, &person).await, log_in(&app, &person).await);
    app.get(format!("/datasets/{}", dataset.id))
        .with_cookies_from(&here)
        .await
        .assert_ok();

    let closed = app
        .delete("/account")
        .form([("current_password", "password")])
        .with_cookies_from(&here)
        .await;
    closed.assert_redirect_to_route(sessions::create, ()).assert_guest();

    assert!(!is_open(&person).await?);
    for browser in [&here, &elsewhere, &closed] {
        app.get("/account")
            .with_cookies_from(browser)
            .await
            .assert_redirect_to_route(sessions::create, ());
    }
    app.get("/api/datasets")
        .token(token.plain_text())
        .await
        .assert_unauthorized();
    log_in(&app, &person).await.assert_invalid(&["email"]);
    assert_eq!(Grant::query().count().await?, 0);
    assert_eq!(Invitation::query().count().await?, 0);

    // The owner still sees that someone opened it, but not who.
    assert_eq!(
        AccessLog::query()
            .filter(AccessLog::user_id.eq(person.id))
            .count()
            .await?,
        1
    );
    app.get(format!("/datasets/{}/log", dataset.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("entries.data.0.name", ())
        .equals("entries.data.0.guest", false);

    Ok(())
}

#[laravel::test]
async fn owners_delete_what_they_own_first(app: Application) -> laravel::Result<()> {
    let (person, other) = (user().await?, user().await?);
    dataset_of(&person).await?;
    project_of(&other, ProjectAccess::Private).await?;

    app.get("/account")
        .acting_as(&person)
        .await
        .assert_inertia()
        .equals("owned.datasets", 1)
        .equals("owned.projects", 0);
    for owner in [&person, &other] {
        close(&app, owner, "current_password", "password")
            .await
            .assert_redirect_to_route(account::show, ());
        assert!(is_open(owner).await?);
    }

    Ok(())
}

#[laravel::test]
async fn closing_needs_the_password(app: Application) -> laravel::Result<()> {
    let person = user().await?;

    for (field, value) in [("current_password", "wrong"), ("email", person.email.as_str())] {
        close(&app, &person, field, value)
            .await
            .assert_invalid_in("close", &["current_password"]);
    }
    assert!(is_open(&person).await?);

    Ok(())
}

#[laravel::test]
async fn someone_from_the_institute_confirms_with_their_address(app: Application) -> laravel::Result<()> {
    let mut person = user().await?;
    update!(person {
        provider: Provider::new("openid"),
        provider_id: "ada-1",
        password: None::<PasswordHash>,
    })
    .await?;

    close(&app, &person, "email", "someone@else.example")
        .await
        .assert_invalid_in("close", &["email"]);
    assert!(is_open(&person).await?);

    close(&app, &person, "email", &person.email.to_uppercase())
        .await
        .assert_redirect_to_route(sessions::create, ());
    assert!(!is_open(&person).await?);

    Ok(())
}

/// Someone may create a dataset in another tab while the form is open.
#[laravel::test]
async fn a_refused_closing_changes_nothing(_app: Application) -> laravel::Result<()> {
    let person = user().await?;
    invited(&person).await?;
    dataset_of(&person).await?;

    assert!(!accounts::close(&person).await?);
    assert!(is_open(&person).await?);
    assert_eq!(Invitation::query().count().await?, 1);

    Ok(())
}
