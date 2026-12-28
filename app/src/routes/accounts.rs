use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::feature::RequireFeature;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::auth::{
    confirmations, password_reset_links, password_resets, registrations, sessions, social, two_step_challenges,
    verifications,
};
use crate::http::middleware::require_two_step;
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
        route.get("/login/code", two_step_challenges::create);
        // Laravel limits the codes per account.
        route.post("/login/code", two_step_challenges::store);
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

    // Setting up two-step sign-in needs these: a confirmed address, the password, and a way out for those who forgot it.
    route
        .middleware(Authenticate)
        .without_middleware::<require_two_step>()
        .group(|route| {
            route.post("/logout", sessions::destroy);

            route.get("/confirm-password", confirmations::create);
            route
                .post("/confirm-password", confirmations::store)
                .middleware(Throttle::per_minute(6).bucket("account-password"));

            route.get("/verify-email", verifications::create);
            route
                .post("/verify-email", verifications::store)
                .middleware(Throttle::per_minute(6).bucket("verification-resend"));
            route
                .get("/verify-email/{id}/{hash}", verifications::show)
                .middleware(Throttle::per_minute(6).bucket("verification-verify"));
        });
}
