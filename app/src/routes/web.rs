use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{CacheHeaders, LimitBody, Throttle, Timeout};
use laravel::prelude::*;

use crate::http::handlers::auth::{
    password_reset_links, password_resets, registrations, sessions, social, verifications,
};
use crate::http::handlers::{datasets, downloads, grants, tiles, uploads, welcome};
use crate::services::large_files::PART_SIZE;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/register", registrations::create);
        route
            .post("/register", registrations::store)
            .middleware(Throttle::per_minute(6).bucket("register"));

        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
        route.get("/auth/{provider}/redirect", social::redirect);
        route.get("/auth/{provider}/callback", social::callback);

        route.get("/forgot-password", password_reset_links::create);
        route
            .post("/forgot-password", password_reset_links::store)
            .middleware(Throttle::per_minute(6).bucket("password-link"));

        route.get("/reset-password/{token}", password_resets::create);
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

    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/datasets", datasets::index);
            route.post("/datasets", datasets::store);
            route.get("/datasets/create", datasets::create);
        });

    // No sign-in in front of these: being sent there would tell a guest that the dataset exists.
    route.get("/datasets/{dataset}", datasets::show);
    route.patch("/datasets/{dataset}", datasets::update);
    route.get("/datasets/{dataset}/edit", datasets::edit);
    route
        .post("/datasets/{dataset}/grants", grants::store)
        .middleware(Throttle::per_minute(20).bucket("grants"));
    route.delete("/datasets/{dataset}/grants/{grant}", grants::destroy);

    route.post("/datasets/{dataset}/versions", uploads::store);
    route.get("/versions/{version}/parts", uploads::index);
    route
        .put("/versions/{version}/parts/{number}", uploads::update)
        .middleware(LimitBody::bytes(PART_SIZE as usize))
        .middleware(Timeout::after(1.hours()));
    route
        .post("/versions/{version}/complete", uploads::complete)
        .middleware(Timeout::after(15.minutes()));
    route
        .delete("/versions/{version}/upload", uploads::destroy)
        .middleware(Timeout::after(5.minutes()));
    route
        .get("/versions/{version}/download", downloads::show)
        .middleware(CacheHeaders::new().private().no_cache());

    route.get("/versions/{version}/raster/{z}/{x}/{y}", tiles::raster);
    route.get("/versions/{version}/vector/{z}/{x}/{y}", tiles::vector);

    route.fallback(async || laravel::abort(404));
}
