//! The settings of each kind of institute system, what it sends, and what the app makes of it.
mod support;

use app::models::User;
use app::settings;
use laravel::auth::social::Provider;
use laravel::feature;
use laravel::http::client;
use laravel::mail;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::institute::{
    TENANT, assert_refused, changed, google, id_token, microsoft, openid, round_trip, set, set_up,
};

async fn account(email: &str) -> laravel::Result<User> {
    User::query().filter(User::email.eq(email)).first_or_fail().await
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

    #[laravel::test]
    async fn details_that_are_only_in_the_token_count(app: Application) -> laravel::Result<()> {
        set_up(openid()).await;

        answer(
            &app,
            json!({
                "aud": "geotrove", "sub": "ada-1", "name": "Ada", "email": "ada@example.org", "email_verified": true,
                "roles": ["staff"],
            }),
            // Empty fields say nothing, so they do not hide what the token says.
            json!({ "sub": "ada-1", "name": "", "email": null, "roles": null }),
        )
        .await
        .assert_authenticated();

        let user = account("ada@example.org").await?;
        assert_eq!(user.name, "Ada");
        assert!(user.email_verified_at.is_some() && user.staff_until.is_some());

        Ok(())
    }

    #[laravel::test]
    async fn an_id_may_be_a_number_in_the_user_details(app: Application) -> laravel::Result<()> {
        set_up(openid()).await;

        answer(
            &app,
            json!({ "aud": "geotrove", "sub": "3" }),
            json!({ "sub": 3, "email": "ada@example.org", "email_verified": true }),
        )
        .await
        .assert_authenticated();
        assert_eq!(account("ada@example.org").await?.provider_id.as_deref(), Some("3"));

        Ok(())
    }

    /// Some systems send the mark as text.
    #[laravel::test]
    async fn an_address_is_confirmed_only_by_the_answer_that_names_it(app: Application) -> laravel::Result<()> {
        set_up(openid()).await;
        let _mail = mail::fake();
        let named = |email: &str, verified: Value| json!({ "email": email, "email_verified": verified });
        let cases = [
            (json!({}), named("a@example.org", json!("true")), "a@example.org", true),
            (
                json!({}),
                named("b@example.org", json!("false")),
                "b@example.org",
                false,
            ),
            (
                named("e@example.org", json!(true)),
                json!({ "email": "e@example.org" }),
                "e@example.org",
                true,
            ),
            (
                named("f@example.org", json!(true)),
                named("f@example.org", json!(false)),
                "f@example.org",
                false,
            ),
            (
                named("old@example.org", json!(true)),
                json!({ "email": "c@example.org" }),
                "c@example.org",
                false,
            ),
            (
                json!({ "email": "d@example.org" }),
                json!({ "email_verified": true }),
                "d@example.org",
                false,
            ),
        ];

        for (mut token, mut user, address, confirmed) in cases {
            token["aud"] = json!("geotrove");
            token["sub"] = json!(address);
            user["sub"] = json!(address);
            answer(&app, token, user).await.assert_authenticated();
            assert_eq!(
                account(address).await?.email_verified_at.is_some(),
                confirmed,
                "{address}"
            );
        }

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

mod google {
    use super::*;

    const OTHER_DOMAIN: &str = "This Google account does not belong to the institute. Choose your institute account.";

    async fn answer(app: &Application, claims: Value) -> TestResponse {
        let _http = client::fake().with(
            "https://oauth2.googleapis.com/token",
            json!({ "access_token": "an-access-token", "id_token": id_token(&claims) }),
        );
        round_trip(app, "google").await
    }

    fn ada() -> Value {
        json!({
            "aud": "geotrove",
            "iss": "https://accounts.google.com",
            "sub": "1",
            "hd": "example.org",
            "name": "Ada",
            "email": "ada@example.org",
            "email_verified": true,
        })
    }

    #[laravel::test]
    async fn an_account_of_the_domain_signs_in(app: Application) -> laravel::Result<()> {
        set_up(google()).await;
        let start = app.get("/auth/google/redirect").await;
        let address = start.header("location").unwrap_or_default().to_owned();
        assert!(address.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(address.contains("hd=example.org"));

        answer(&app, ada()).await.assert_authenticated();

        let user = account("ada@example.org").await?;
        assert_eq!(user.provider, Some(Provider::GOOGLE));
        assert!(user.email_verified_at.is_some() && user.staff_until.is_some());

        Ok(())
    }

    #[laravel::test]
    async fn an_account_from_elsewhere_is_told_to_choose_another(app: Application) -> laravel::Result<()> {
        set_up(google()).await;

        // A personal account has no domain, whatever its address is.
        for domain in [Value::Null, json!("example.com"), json!("sub.example.org")] {
            let response = answer(&app, changed(ada(), "/hd", domain)).await;
            assert_refused(&app, &response, OTHER_DOMAIN).await;
        }
        assert_eq!(User::query().count().await?, 0);

        Ok(())
    }

    #[laravel::test]
    async fn an_id_token_from_someone_else_is_refused(app: Application) -> laravel::Result<()> {
        set_up(google()).await;

        for (place, value) in [
            ("/iss", json!("https://id.example.org")),
            ("/aud", json!("another-app")),
            ("/sub", json!("")),
        ] {
            answer(&app, changed(ada(), place, value))
                .await
                .assert_status(502)
                .assert_guest();
        }
        assert_eq!(User::query().count().await?, 0);

        Ok(())
    }
}

#[laravel::test]
async fn a_change_takes_effect_without_a_restart(app: Application) -> laravel::Result<()> {
    let goes_to = async |provider: &str| {
        let response = app.get(format!("/auth/{provider}/redirect")).await;
        response.header("location").unwrap_or_default().to_owned()
    };

    // Without the secret, the button would lead nowhere.
    set(openid()).await?;
    app.get("/login").await.assert_inertia().equals("institutes", json!([]));
    app.get("/auth/openid/redirect").await.assert_not_found();

    set_up(openid()).await;
    assert!(goes_to("openid").await.starts_with("https://id.example.org/authorize?"));

    let moved = json!("https://new.example.org/authorize");
    set_up(changed(openid(), "/openid_sign_in/authorize_url", moved)).await;
    assert!(
        goes_to("openid")
            .await
            .starts_with("https://new.example.org/authorize?")
    );

    set_up(microsoft()).await;
    let mut unnamed = openid();
    unnamed["openid_sign_in"]
        .as_object_mut()
        .expect("settings")
        .remove("name");
    set(unnamed).await?;
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institutes.1.name", "your institute account");

    feature::forget(settings::openid_sign_in).await?;
    app.get("/auth/openid/redirect").await.assert_not_found();
    let address = goes_to("microsoft").await;
    assert!(address.starts_with(&format!(
        "https://login.microsoftonline.com/{TENANT}/oauth2/v2.0/authorize?"
    )));
    app.get("/login").await.assert_inertia().equals(
        "institutes",
        json!([{ "name": "Microsoft", "url": "/auth/microsoft/redirect" }]),
    );

    Ok(())
}

#[laravel::test]
async fn settings_that_fit_are_accepted(_app: Application) -> laravel::Result<()> {
    for url in ["http://localhost:8080/token", "https://id.example.org/token?a=b"] {
        set(changed(openid(), "/openid_sign_in/token_url", json!(url))).await?;
    }

    // An address may be written in any case, and Google sends it in lower case.
    set(changed(google(), "/google_sign_in/domain", json!("Example.ORG"))).await?;
    set(microsoft()).await
}

#[laravel::test]
async fn an_unknown_field_is_named(_app: Application) {
    // Otherwise nobody would notice that a misspelt mark makes no one staff.
    let mut settings = openid();
    settings["openid_sign_in"]["staff_clam"] = json!("roles=staff");

    let error = set(settings).await.unwrap_err();
    assert_eq!(error.status(), 422);
    assert!(error.to_string().contains("staff_clam"), "{error}");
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
    .map(|tenant| (microsoft(), "/microsoft_sign_in/tenant", json!(tenant), "`tenant`"));
    let domains = [
        "",
        "example",
        "*",
        "@example.org",
        "https://example.org",
        "example.org, example.com",
        "gmail.com",
    ]
    .map(|domain| (google(), "/google_sign_in/domain", json!(domain), "`domain`"));
    let claims = ["staff", "roles=", "=staff", "roles= "]
        .map(|claim| (openid(), "/openid_sign_in/staff_claim", json!(claim), "`staff_claim`"));
    // Over these, the secret and the tokens would cross the network in the clear.
    let addresses = [
        ("/openid_sign_in/token_url", "http://id.example.org/token"),
        ("/openid_sign_in/user_url", "http://localhost.example.org/user"),
        ("/openid_sign_in/authorize_url", "/authorize"),
        ("/openid_sign_in/authorize_url", ""),
    ]
    .map(|(place, url)| (openid(), place, json!(url), "https://"));
    let others = [
        ("/openid_sign_in", json!({}), "authorize_url"),
        ("/openid_sign_in/client_id", json!(" "), "`client_id`"),
        ("/openid_sign_in/name", json!(""), "`name`"),
    ]
    .map(|(place, value, reason)| (openid(), place, value, reason));

    for (settings, place, value, reason) in tenants
        .into_iter()
        .chain(domains)
        .chain(claims)
        .chain(addresses)
        .chain(others)
    {
        let error = set(changed(settings, place, value.clone())).await.unwrap_err();
        assert_eq!(error.status(), 422);
        assert!(error.to_string().contains(reason), "{place} = {value}: {error}");
    }
}
