mod support;

use app::http::handlers::auth::{sessions, verifications};
use app::http::handlers::datasets;
use app::models::User;
use app::settings;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::auth::social::{self, FakeUser, Provider};
use laravel::auth::{ResetPasswordEmail, VerificationEmail};
use laravel::feature;
use laravel::http::client;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use support::{in_days, user};

const TENANT: &str = "72f988bf-86f1-41af-91ab-2d7cd011db47";

fn openid() -> Value {
    json!({
        "system": { "openid": {
            "authorize_url": "https://id.example.org/authorize",
            "token_url": "https://id.example.org/token",
            "user_url": "https://id.example.org/user",
        } },
        "client_id": "geotrove",
        "name": "Example Institute",
        "staff_claim": "roles=staff",
    })
}

fn microsoft() -> Value {
    json!({
        "system": { "microsoft": { "tenant": TENANT } },
        "client_id": "geotrove",
        "staff_claim": "roles=staff",
    })
}

/// Sets up the sign-in as an administrator does, while the app runs.
async fn set_up(sign_in: Value) {
    set(sign_in).await.expect("settings that fit");
    let secret = feature::find("institute_client_secret").expect("the setting");
    settings::store(&secret, "a-secret").await.expect("a secret");
}

async fn set(sign_in: Value) -> laravel::Result<()> {
    let setting = feature::find("institute_sign_in").expect("the setting");
    settings::store(&setting, &sign_in.to_string()).await
}

/// Someone at the institute, with the mark that makes them staff.
fn ada() -> FakeUser {
    social::User::fake("ada-1")
        .name("Ada Lovelace")
        .verified_email("Ada@Example.org")
        .raw(json!({ "roles": ["user", "staff"] }))
}

/// Comes back from the institute's system as this person.
async fn sign_in(app: &Application, person: FakeUser) -> TestResponse {
    let _social = social::fake().with("openid", person);
    app.get("/auth/openid/callback").await
}

async fn account(email: &str) -> laravel::Result<User> {
    User::query().filter(User::email.eq(email)).first_or_fail().await
}

async fn reloaded(user: &User) -> laravel::Result<User> {
    User::find_or_fail(user.id).await
}

/// Nobody is signed in, and the sign-in page says why.
async fn assert_refused(app: &Application, response: &TestResponse, why: &str) {
    response.assert_redirect_to_route(sessions::create, ()).assert_guest();
    app.get("/login")
        .with_cookies_from(response)
        .await
        .assert_inertia()
        .equals("errors.institute", why);
}

const CANCELLED: &str = "The sign-in was cancelled.";
const EXPIRED: &str = "The sign-in took too long or was already used. Please try again.";
const NO_ADDRESS: &str = "Your institute account has no email address that we can use.";
const UNCONFIRMED: &str = "This email address already has an account here, and the institute has not confirmed that the \
     address is yours. Sign in with your password instead.";
const DISABLED: &str = "This account is disabled. Ask an administrator for help.";
const TAKEN: &str =
    "This email address already belongs to another institute account here. Ask your administrator for help.";

#[laravel::test]
async fn the_first_sign_in_makes_an_account_and_the_next_finds_it(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let mail = mail::fake();

    sign_in(&app, ada())
        .await
        .assert_redirect_to_route(datasets::index, ())
        .assert_authenticated();

    let first = account("ada@example.org").await?;
    assert_eq!(first.name, "Ada Lovelace");
    assert!(first.email_verified_at.is_some());
    assert!(first.password.is_none());
    assert!(mail.queued::<VerificationEmail>().is_empty());

    // The address changed at the institute; the id did not.
    sign_in(&app, ada().verified_email("ada.king@example.org"))
        .await
        .assert_authenticated_as(&first);
    assert_eq!(User::query().count().await?, 1);
    assert_eq!(reloaded(&first).await?.email, "ada@example.org");

    Ok(())
}

#[laravel::test]
async fn only_the_staff_mark_makes_someone_staff(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let _now = app.freeze_second();
    let month: Option<Timestamp> = in_days(30);

    for claims in [
        json!({ "roles": ["staff"] }),
        json!({ "roles": "staff" }),
        json!({ "roles": ["user", "staff"], "groups": [] }),
    ] {
        sign_in(&app, ada().raw(claims.clone())).await.assert_authenticated();
        assert_eq!(account("ada@example.org").await?.staff_until, month, "{claims}");
    }

    // Someone who lost the mark, or a guest of the institute's system.
    for claims in [
        json!({ "roles": ["guest"] }),
        json!({ "roles": ["staff-guest"] }),
        json!({ "roles": "guest staff" }),
        json!({ "roles": { "staff": true } }),
        json!({ "roles": null }),
        json!({ "groups": ["staff"] }),
        Value::Null,
    ] {
        let mut user = account("ada@example.org").await?;
        update!(user {
            staff_until: month,
            staff_by_hand_until: month
        })
        .await?;

        sign_in(&app, ada().raw(claims.clone())).await.assert_authenticated();

        let user = reloaded(&user).await?;
        assert_eq!(user.staff_until, None, "{claims}");
        assert_eq!(user.staff_by_hand_until, month, "{claims}");
    }

    Ok(())
}

#[laravel::test]
async fn a_disabled_account_is_refused_and_stays_as_it_is(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    sign_in(&app, ada().raw(json!({}))).await.assert_authenticated();
    let mut linked = account("ada@example.org").await?;
    let mut other = create!(User::factory().unverified() { email: "grace@example.org" }).await?;
    update!(linked {
        disabled_at: laravel::now(),
        last_login_at: None::<Timestamp>
    })
    .await?;
    update!(other {
        disabled_at: laravel::now()
    })
    .await?;

    let grace = social::User::fake("grace-1").verified_email("grace@example.org");
    for person in [ada(), grace] {
        assert_refused(&app, &sign_in(&app, person).await, DISABLED).await;
    }

    let (linked, other) = (reloaded(&linked).await?, reloaded(&other).await?);
    assert_eq!((linked.staff_until, linked.last_login_at), (None, None));
    assert_eq!((other.email_verified_at, other.provider_id), (None, None));

    Ok(())
}

#[laravel::test]
async fn the_staff_mark_may_be_a_flag(app: Application) -> laravel::Result<()> {
    set_up(changed(
        openid(),
        "/staff_claim",
        json!("https://example.org/employee = true"),
    ))
    .await;
    for (flag, is_staff) in [(true, true), (false, false)] {
        sign_in(&app, ada().raw(json!({ "https://example.org/employee": flag })))
            .await
            .assert_authenticated();
        assert_eq!(account("ada@example.org").await?.staff_until.is_some(), is_staff);
    }

    Ok(())
}

#[laravel::test]
async fn without_a_staff_claim_nobody_becomes_staff(app: Application) -> laravel::Result<()> {
    set_up(changed(openid(), "/staff_claim", Value::Null)).await;
    sign_in(&app, ada()).await.assert_authenticated();
    assert_eq!(account("ada@example.org").await?.staff_until, None);

    Ok(())
}

#[laravel::test]
async fn a_password_makes_nobody_staff(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let mut user = user().await?;
    let ends = in_days(2);
    update!(user {
        provider: Provider::new("openid"),
        provider_id: "ada-1",
        staff_until: ends
    })
    .await?;
    let user = reloaded(&user).await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_authenticated_as(&user);

    assert_eq!(reloaded(&user).await?.staff_until, user.staff_until);

    Ok(())
}

#[laravel::test]
async fn a_confirmed_address_links_an_existing_account(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let user = create!(User::factory() { email: "ada@example.org", name: "Ada" }).await?;

    sign_in(&app, ada()).await.assert_authenticated_as(&user);

    let linked = reloaded(&user).await?;
    assert_eq!(linked.provider_id.as_deref(), Some("ada-1"));
    assert_eq!(linked.name, "Ada");
    assert!(linked.staff_until.is_some());

    // The password still works, because its owner had confirmed the address too.
    app.post("/login")
        .form([("email", "ada@example.org"), ("password", "password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn linking_locks_out_whoever_registered_the_address_first(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let user = create!(User::factory().unverified() { email: "ada@example.org", name: "Mallory" }).await?;
    let mallory = app
        .post("/login")
        .form([
            ("email", "ada@example.org"),
            ("password", "password"),
            ("remember", "true"),
        ])
        .await;
    app.get("/verify-email").with_cookies_from(&mallory).await.assert_ok();

    sign_in(&app, ada()).await.assert_authenticated_as(&user);

    let linked = reloaded(&user).await?;
    assert!(linked.email_verified_at.is_some());
    assert_eq!(linked.name, "Ada Lovelace");

    app.get("/datasets")
        .with_cookies_from(&mallory)
        .await
        .assert_redirect_to_route(sessions::create, ());
    app.post("/login")
        .form([("email", "ada@example.org"), ("password", "password")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_reused_address_does_not_inherit_the_older_account(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    sign_in(&app, ada()).await.assert_authenticated();
    let before = account("ada@example.org").await?;

    let response = sign_in(&app, social::User::fake("ada-2").verified_email("ada@example.org")).await;

    assert_refused(&app, &response, TAKEN).await;
    let after = reloaded(&before).await?;
    assert_eq!(after.provider_id.as_deref(), Some("ada-1"));
    assert_eq!(after.staff_until, before.staff_until);

    Ok(())
}

#[laravel::test]
async fn an_unconfirmed_address_never_opens_an_existing_account(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    for user in [
        create!(User::factory() { email: "ada@example.org" }).await?,
        create!(User::factory().unverified() { email: "grace@example.org" }).await?,
    ] {
        let person = social::User::fake("mallory-1").unverified_email(&user.email);
        let response = sign_in(&app, person).await;

        assert_refused(&app, &response, UNCONFIRMED).await;
        assert_eq!(reloaded(&user).await?.provider_id, None);
    }

    Ok(())
}

#[laravel::test]
async fn a_new_account_with_an_unconfirmed_address_confirms_it_by_email(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let mail = mail::fake();
    let person = || ada().unverified_email("ada@example.org");

    let response = sign_in(&app, person()).await;
    response
        .assert_redirect_to_route(verifications::create, ())
        .assert_authenticated();
    let user = account("ada@example.org").await?;
    assert!(user.email_verified_at.is_none());

    // Signing in again neither confirms the address nor sends another email.
    sign_in(&app, person()).await.assert_authenticated_as(&user);
    assert!(reloaded(&user).await?.email_verified_at.is_none());

    let emails = mail.queued::<VerificationEmail>();
    assert_eq!(emails.len(), 1);
    app.get(&emails[0].mailable().url).acting_as(&user).await;
    assert!(reloaded(&user).await?.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn the_institute_can_confirm_the_address_later(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let _mail = mail::fake();
    sign_in(&app, ada().unverified_email("ada@example.org")).await;

    // Another address says nothing about the one of the account.
    sign_in(&app, ada().verified_email("ada.king@example.org")).await;
    assert!(account("ada@example.org").await?.email_verified_at.is_none());

    sign_in(&app, ada()).await.assert_authenticated();
    assert!(account("ada@example.org").await?.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn whoever_confirms_an_address_takes_it_from_an_unconfirmed_institute_account(
    app: Application,
) -> laravel::Result<()> {
    set_up(openid()).await;
    let mail = mail::fake();
    let mallory = || {
        social::User::fake("mallory-1")
            .unverified_email("ada@example.org")
            .raw(json!({ "roles": "staff" }))
    };

    // By a new password, which needs the mailbox.
    let session = sign_in(&app, mallory()).await;
    let user = account("ada@example.org").await?;
    app.post("/forgot-password").form([("email", "ada@example.org")]).await;
    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();
    let reset = |token: String| {
        app.post("/reset-password").form([
            ("token", token),
            ("email", "ada@example.org".to_owned()),
            ("password", "a-new-password".to_owned()),
            ("password_confirmation", "a-new-password".to_owned()),
        ])
    };

    // A wrong token changes nothing.
    reset("wrong".to_owned()).await.assert_invalid(&["email"]);
    assert!(reloaded(&user).await?.provider_id.is_some());

    reset(token).await.assert_redirect_to_route(sessions::create, ());
    let freed = reloaded(&user).await?;
    assert_eq!(
        (freed.provider, freed.provider_id, freed.staff_until),
        (None, None, None)
    );
    app.get("/verify-email")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to_route(sessions::create, ());
    assert_refused(&app, &sign_in(&app, mallory()).await, UNCONFIRMED).await;

    Ok(())
}

#[laravel::test]
async fn a_confirmed_institute_account_ends_the_sessions_of_an_unconfirmed_one(
    app: Application,
) -> laravel::Result<()> {
    set_up(openid()).await;
    let _mail = mail::fake();
    let mallory = || social::User::fake("mallory-1").unverified_email("ada@example.org");

    // Neither person has a password, and sessions depend on it.
    let session = sign_in(&app, mallory()).await;
    app.get("/verify-email").with_cookies_from(&session).await.assert_ok();
    let user = account("ada@example.org").await?;

    sign_in(&app, ada()).await.assert_authenticated_as(&user);

    assert_eq!(reloaded(&user).await?.provider_id.as_deref(), Some("ada-1"));
    app.get("/datasets")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to_route(sessions::create, ());
    assert_refused(&app, &sign_in(&app, mallory()).await, UNCONFIRMED).await;

    Ok(())
}

#[laravel::test]
async fn an_account_without_a_password_can_set_one(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let mail = mail::fake();
    sign_in(&app, ada()).await.assert_authenticated();
    let user = account("ada@example.org").await?;

    for password in ["", "password"] {
        app.post("/login")
            .form([("email", "ada@example.org"), ("password", password)])
            .await
            .assert_guest();
    }

    app.post("/forgot-password").form([("email", "ada@example.org")]).await;
    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", "ada@example.org"),
            ("password", "a-new-password"),
            ("password_confirmation", "a-new-password"),
        ])
        .await
        .assert_redirect_to_route(sessions::create, ());

    app.post("/login")
        .form([("email", "ada@example.org"), ("password", "a-new-password")])
        .await
        .assert_authenticated_as(&user);
    // The address was confirmed, so the institute account still belongs to the same person.
    sign_in(&app, ada()).await.assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_profile_that_cannot_be_stored_is_refused_or_cleaned(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    let long = format!("{}@example.org", "a".repeat(250));
    for person in [
        social::User::fake("1"),
        social::User::fake("1").verified_email("not an address"),
        social::User::fake("1").verified_email("ada\0@example.org"),
        social::User::fake("1").verified_email(long),
    ] {
        let response = sign_in(&app, person).await;
        assert_refused(&app, &response, NO_ADDRESS).await;
    }

    sign_in(&app, ada().name(format!(" \0{}", "é".repeat(300))))
        .await
        .assert_authenticated();
    assert_eq!(account("ada@example.org").await?.name, "é".repeat(255));

    sign_in(
        &app,
        social::User::fake("2").name(" ").verified_email("grace@example.org"),
    )
    .await
    .assert_authenticated();
    assert_eq!(account("grace@example.org").await?.name, "grace@example.org");

    Ok(())
}

#[laravel::test]
async fn cancelling_leads_back_to_the_sign_in_page(app: Application) {
    set_up(openid()).await;
    let social = social::fake().denied("openid");
    let response = app.get("/auth/openid/callback").await;
    drop(social);
    assert_refused(&app, &response, CANCELLED).await;

    // Not started here, or finished before.
    let response = app.get("/auth/openid/callback?code=1&state=2").await;
    assert_refused(&app, &response, EXPIRED).await;
}

#[laravel::test]
async fn the_sign_in_page_offers_the_institute(app: Application) {
    set_up(openid()).await;
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institute.name", "Example Institute")
        .equals("institute.url", "/auth/openid/redirect");
}

#[laravel::test]
async fn without_a_provider_there_is_no_institute_sign_in(app: Application) {
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institute", Value::Null);

    for provider in ["openid", "microsoft", "google"] {
        app.get(format!("/auth/{provider}/redirect")).await.assert_not_found();
        app.get(format!("/auth/{provider}/callback")).await.assert_not_found();
    }
}

fn with_another_provider_set_up() -> Application {
    app::testing::configure()
        .with_envs([("GOOGLE_CLIENT_ID", "geotrove"), ("GOOGLE_CLIENT_SECRET", "a-secret")])
        .create()
}

#[laravel::test(app = with_another_provider_set_up)]
async fn only_the_chosen_provider_answers(app: Application) {
    set_up(openid()).await;
    let _social = social::fake().with("google", ada()).with("microsoft", ada());

    for provider in ["google", "microsoft", "github", "OPENID"] {
        app.get(format!("/auth/{provider}/redirect")).await.assert_not_found();
        app.get(format!("/auth/{provider}/callback"))
            .await
            .assert_not_found()
            .assert_guest();
    }
}

#[laravel::test]
async fn the_shared_user_does_not_show_how_someone_signs_in(app: Application) -> laravel::Result<()> {
    set_up(openid()).await;
    sign_in(&app, ada()).await.assert_authenticated();

    app.get("/datasets")
        .acting_as(&account("ada@example.org").await?)
        .await
        .assert_inertia()
        .equals("auth.user.email", "ada@example.org")
        .missing("auth.user.provider")
        .missing("auth.user.provider_id")
        .missing("auth.user.staff_until")
        .missing("auth.user.staff_by_hand_until");

    Ok(())
}

/// Goes to the provider and comes back, with the framework's own checks in between.
async fn round_trip(app: &Application, provider: &str) -> TestResponse {
    let start = app.get(format!("/auth/{provider}/redirect")).await;
    let address = start.header("location").unwrap_or_default().to_owned();
    let state = address
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("state="))
        .unwrap_or_default();

    app.get(format!("/auth/{provider}/callback?code=a-code&state={state}"))
        .with_cookies_from(&start)
        .await
}

/// An ID token as the provider's token address sends it. The connection vouches for it, not the signature.
fn id_token(claims: &Value) -> String {
    format!("e30.{}.", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

mod openid_provider {
    use super::*;

    async fn answer(app: &Application, token: Value, user: Value) -> TestResponse {
        let _http = client::fake()
            .with(
                "https://id.example.org/token",
                json!({
                    "access_token": "an-access-token",
                    "id_token": id_token(&token),
                }),
            )
            .with("https://id.example.org/user", user);
        round_trip(app, "openid").await
    }

    #[laravel::test]
    async fn the_user_details_make_the_account(app: Application) -> laravel::Result<()> {
        set_up(openid()).await;
        let start = app.get("/auth/openid/redirect").await;
        assert!(
            start
                .header("location")
                .unwrap_or_default()
                .starts_with("https://id.example.org/authorize?client_id=geotrove&")
        );

        answer(
            &app,
            json!({ "aud": "geotrove", "sub": "ada-1" }),
            json!({ "sub": "ada-1", "name": "Ada", "email": "ada@example.org", "email_verified": true, "roles": ["staff"] }),
        )
        .await
        .assert_authenticated();

        let user = account("ada@example.org").await?;
        assert_eq!(user.provider_id.as_deref(), Some("ada-1"));
        assert!(user.email_verified_at.is_some() && user.staff_until.is_some());

        Ok(())
    }

    #[laravel::test]
    async fn details_that_do_not_fit_the_token_are_refused(app: Application) -> laravel::Result<()> {
        set_up(openid()).await;
        let details = |id: &str| json!({ "sub": id, "email": "ada@example.org", "email_verified": true });
        let long = "a".repeat(256);

        for (token, user) in [
            (json!({ "aud": "geotrove", "sub": "ada-1" }), details("ada-2")),
            (json!({ "aud": "geotrove" }), details("ada-1")),
            (json!({ "aud": "another-app", "sub": "ada-1" }), details("ada-1")),
            (json!({ "aud": "geotrove", "sub": "a\0" }), details("a\0")),
            (json!({ "aud": "geotrove", "sub": long }), details(&long)),
            (json!({ "aud": "geotrove", "sub": "" }), details("")),
        ] {
            answer(&app, token, user).await.assert_status(502).assert_guest();
        }
        assert_eq!(User::query().count().await?, 0);

        Ok(())
    }
}

#[laravel::test]
async fn microsoft_passes_on_the_staff_mark_and_whether_the_address_is_confirmed(
    app: Application,
) -> laravel::Result<()> {
    set_up(microsoft()).await;
    let _mail = mail::fake();
    for (id, email, confirmed) in [("1", "ada@example.org", true), ("2", "grace@example.org", false)] {
        let token = id_token(&json!({
            "aud": "geotrove",
            "iss": format!("https://login.microsoftonline.com/{TENANT}/v2.0"),
            "tid": TENANT,
            "oid": id,
            "email": email,
            "xms_edov": confirmed,
            "roles": ["staff"],
        }));
        let _http = client::fake().with(
            &format!("https://login.microsoftonline.com/{TENANT}/oauth2/v2.0/token"),
            json!({ "access_token": "an-access-token", "id_token": token }),
        );

        round_trip(&app, "microsoft").await.assert_authenticated();

        let user = account(email).await?;
        assert!(user.staff_until.is_some());
        assert_eq!(user.email_verified_at.is_some(), confirmed);
    }

    Ok(())
}

/// The same settings with another value at this place.
fn changed(mut sign_in: Value, place: &str, value: Value) -> Value {
    *sign_in.pointer_mut(place).expect("a place in the settings") = value;
    sign_in
}

#[laravel::test]
async fn an_id_token_from_another_organisation_is_refused(app: Application) -> laravel::Result<()> {
    set_up(microsoft()).await;
    let other = "11111111-2222-3333-4444-555555555555";

    for (tenant, issuer) in [(other, other), (TENANT, other), (other, TENANT)] {
        let token = id_token(&json!({
            "aud": "geotrove",
            "iss": format!("https://login.microsoftonline.com/{issuer}/v2.0"),
            "tid": tenant,
            "oid": "1",
            "email": "ada@example.org",
            "xms_edov": true,
            "roles": ["staff"],
        }));
        let _http = client::fake().with(
            &format!("https://login.microsoftonline.com/{TENANT}/oauth2/v2.0/token"),
            json!({ "access_token": "an-access-token", "id_token": token }),
        );

        round_trip(&app, "microsoft").await.assert_status(502).assert_guest();
    }
    assert_eq!(User::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_change_takes_effect_without_a_restart(app: Application) -> laravel::Result<()> {
    let goes_to = async |provider: &str| {
        let response = app.get(format!("/auth/{provider}/redirect")).await;
        response.header("location").unwrap_or_default().to_owned()
    };

    // Without the secret, the button would lead nowhere.
    set(openid()).await?;
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institute", Value::Null);
    app.get("/auth/openid/redirect").await.assert_not_found();

    set_up(openid()).await;
    assert!(goes_to("openid").await.starts_with("https://id.example.org/authorize?"));

    let moved = json!("https://new.example.org/authorize");
    set_up(changed(openid(), "/system/openid/authorize_url", moved)).await;
    assert!(
        goes_to("openid")
            .await
            .starts_with("https://new.example.org/authorize?")
    );

    set_up(microsoft()).await;
    app.get("/auth/openid/redirect").await.assert_not_found();
    let address = goes_to("microsoft").await;
    assert!(address.starts_with(&format!(
        "https://login.microsoftonline.com/{TENANT}/oauth2/v2.0/authorize?"
    )));
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institute.name", "your institute account");

    Ok(())
}

#[laravel::test]
async fn settings_that_fit_are_accepted(_app: Application) -> laravel::Result<()> {
    for url in ["http://localhost:8080/token", "https://id.example.org/token?a=b"] {
        set(changed(openid(), "/system/openid/token_url", json!(url))).await?;
    }

    set(microsoft()).await
}

#[laravel::test]
async fn settings_that_cannot_work_are_refused_with_a_reason(_app: Application) {
    let tenants = [
        "",
        "common",
        "organizations",
        "consumers",
        "Common",
        "example.org",
        // Everyone with a personal Microsoft account.
        "9188040d-6c67-4c5b-b112-36a304b66dad",
        "9188040D-6C67-4C5B-B112-36A304B66DAD",
    ]
    .map(|tenant| (microsoft(), "/system/microsoft/tenant", json!(tenant), "`tenant`"));
    let claims =
        ["staff", "roles=", "=staff", "roles= "].map(|claim| (openid(), "/staff_claim", json!(claim), "`staff_claim`"));
    // Over these, the secret and the tokens would cross the network in the clear.
    let addresses = [
        ("/system/openid/token_url", "http://id.example.org/token"),
        ("/system/openid/user_url", "http://localhost.example.org/user"),
        ("/system/openid/authorize_url", "/authorize"),
        ("/system/openid/authorize_url", ""),
    ]
    .map(|(place, url)| (openid(), place, json!(url), "https://"));
    let others = [
        ("/system", json!("saml"), "saml"),
        ("/system", json!({ "openid": {} }), "authorize_url"),
        ("/client_id", json!(" "), "`client_id`"),
        ("/name", json!(""), "`name`"),
    ]
    .map(|(place, value, reason)| (openid(), place, value, reason));

    for (settings, place, value, reason) in tenants.into_iter().chain(claims).chain(addresses).chain(others) {
        let error = set(changed(settings, place, value.clone())).await.unwrap_err();
        assert_eq!(error.status(), 422);
        assert!(error.to_string().contains(reason), "{place} = {value}: {error}");
    }
}
