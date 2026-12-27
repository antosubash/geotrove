//! Setting up the institute sign-in, and going through it.

use app::http::handlers::auth::sessions;
use app::settings;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::feature;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

pub const TENANT: &str = "72f988bf-86f1-41af-91ab-2d7cd011db47";

pub fn openid() -> Value {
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

pub fn microsoft() -> Value {
    json!({
        "system": { "microsoft": { "tenant": TENANT } },
        "client_id": "geotrove",
        "staff_claim": "roles=staff",
    })
}

/// Google, for the accounts of one domain. It sends no roles, so the domain is the staff mark.
pub fn google() -> Value {
    json!({
        "system": { "google": { "domain": "example.org" } },
        "client_id": "geotrove",
        "staff_claim": "hd=example.org",
    })
}

/// The same settings with another value at this place.
pub fn changed(mut sign_in: Value, place: &str, value: Value) -> Value {
    *sign_in.pointer_mut(place).expect("a place in the settings") = value;
    sign_in
}

/// Sets up the sign-in as an administrator does, while the app runs.
pub async fn set_up(sign_in: Value) {
    set(sign_in).await.expect("settings that fit");
    let secret = feature::find("institute_client_secret").expect("the setting");
    settings::store(&secret, "a-secret").await.expect("a secret");
}

pub async fn set(sign_in: Value) -> laravel::Result<()> {
    let setting = feature::find("institute_sign_in").expect("the setting");
    settings::store(&setting, &sign_in.to_string()).await
}

/// Nobody is signed in, and the sign-in page says why.
pub async fn assert_refused(app: &Application, response: &TestResponse, why: &str) {
    response.assert_redirect_to_route(sessions::create, ()).assert_guest();
    app.get("/login")
        .with_cookies_from(response)
        .await
        .assert_inertia()
        .equals("errors.institute", why);
}

/// Goes to the provider and comes back, with the framework's own checks in between.
pub async fn round_trip(app: &Application, provider: &str) -> TestResponse {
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
pub fn id_token(claims: &Value) -> String {
    format!("e30.{}.", URL_SAFE_NO_PAD.encode(claims.to_string()))
}
