use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::feature::RequireFeature;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::auth::{
    password_reset_links, password_resets, registrations, sessions, social, verifications,
};
use crate::settings;

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route
            .middleware(RequireFeature::new(settings::open_registration).otherwise(async || laravel::abort(404)))
            .group(|route| {
                route.get("/register", registrations::create);
                route
                    .post("/register", registrations::store)
                    .middleware(Throttle::per_minute(6).bucket("register"));
            });

        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
        route.get("/auth/{provider}/redirect", social::redirect);
        route.get("/auth/{provider}/callback", social::callback);

        route.get("/forgot-password", password_reset_links::create);
        route
            .post("/forgot-password", password_reset_links::store)
            .middleware(Throttle::per_minute(6).bucket("password-link"));

        route.get("/reset-password", password_resets::create);
        route
            .post("/reset-password", password_resets::store)
            .middleware(Throttle::per_minute(6).bucket("password-reset"));
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);

        route.get("/verify-email", verifications::create);
        route
            .post("/verify-email", verifications::store)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", verifications::show)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));
    });
}
