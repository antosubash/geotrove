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

/// The setting of each system, under its name. The three can be on together.
pub fn openid() -> Value {
    json!({ "openid_sign_in": {
        "authorize_url": "https://id.example.org/authorize",
        "token_url": "https://id.example.org/token",
        "user_url": "https://id.example.org/user",
        "client_id": "geotrove",
        "name": "Example Institute",
        "staff_claim": "roles=staff",
    } })
}

pub fn microsoft() -> Value {
    json!({ "microsoft_sign_in": { "tenant": TENANT, "client_id": "geotrove", "staff_claim": "roles=staff" } })
}

/// For the accounts of one domain. Google sends no roles, so the domain is the staff mark.
pub fn google() -> Value {
    json!({ "google_sign_in": { "domain": "example.org", "client_id": "geotrove", "staff_claim": "hd=example.org" } })
}

/// The same settings with another value at this place.
pub fn changed(mut sign_in: Value, place: &str, value: Value) -> Value {
    *sign_in.pointer_mut(place).expect("a place in the settings") = value;
    sign_in
}

/// Sets up a system as an administrator does, while the app runs.
pub async fn set_up(sign_in: Value) {
    for name in sign_in.as_object().expect("settings").keys() {
        store(&name.replace("sign_in", "client_secret"), "a-secret")
            .await
            .expect("a secret");
    }
    set(sign_in).await.expect("settings that fit");
}

pub async fn set(sign_in: Value) -> laravel::Result<()> {
    for (name, value) in sign_in.as_object().expect("settings") {
        store(name, &value.to_string()).await?;
    }
    Ok(())
}

async fn store(name: &str, text: &str) -> laravel::Result<()> {
    settings::store(&feature::find(name).expect("the setting"), text).await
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
