use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::feature::RequireFeature;
use laravel::http::middleware::{CacheHeaders, Throttle};
use laravel::prelude::*;

use crate::http::handlers::admin::{self, accounts, conversions, storage};
use crate::http::handlers::auth::{
    password_reset_links, password_resets, registrations, sessions, social, verifications,
};
use crate::http::handlers::{
    access_logs, assistants, catalog, dataset_projects, datasets, downloads, grants, images, imports, invitations,
    projects, proposals, styles, tiles, tokens, welcome, withdrawals,
};
use crate::http::middleware::{administrators_only, limit_guest_downloads, limit_guest_tiles};
use crate::settings;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    // For everyone: each sees what they may, and a guest sees nothing until datasets can be public.
    route.get("/catalog", catalog::index);
    route.get("/catalog/outlines", catalog::outlines);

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

    // For guests and for people who are signed in: the page says what each has to do.
    route.get("/invitations", invitations::show);
    route
        .post("/invitations", invitations::accept)
        .middleware(Throttle::per_minute(12).bucket("invitation-accept"));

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

            route.get("/projects", projects::index);
            route.post("/projects", projects::store);

            route.get("/proposals", proposals::index);
            route.get("/proposals/{proposal}", proposals::show);
            route.post("/proposals/{proposal}/confirm", proposals::confirm);
            route.delete("/proposals/{proposal}", proposals::destroy);

            route.get("/tokens", tokens::index);
            route
                .post("/tokens", tokens::store)
                .middleware(Throttle::per_minute(12).bucket("tokens"));
            route.delete("/tokens/{token}", tokens::destroy);
            // Each request asks Zenodo, which limits how often this server may do that.
            route
                .get("/imports/zenodo", imports::create)
                .middleware(Throttle::per_minute(20).bucket("zenodo"));
            route
                .post("/imports/zenodo", imports::store)
                .middleware(Throttle::per_minute(20).bucket("zenodo"));
        });

    // No sign-in in front of these: being sent there would tell a guest that the dataset exists.
    route.get("/datasets/{dataset}", datasets::show);
    route.patch("/datasets/{dataset}", datasets::update);
    route.delete("/datasets/{dataset}", datasets::destroy);
    route.get("/datasets/{dataset}/edit", datasets::edit);
    route.get("/datasets/{dataset}/log", access_logs::index);
    route.get("/datasets/{dataset}/project", dataset_projects::edit);
    route.patch("/datasets/{dataset}/project", dataset_projects::update);
    route.put("/datasets/{dataset}/assistants", assistants::update);
    route
        .post("/datasets/{dataset}/grants", grants::store)
        .middleware(Throttle::per_minute(20).bucket("grants"));
    route.delete("/datasets/{dataset}/grants/{grant}", grants::destroy);

    route.get("/datasets/{dataset}/images.geojson", images::index);
    route.get("/images/{image}/original", images::original);
    route.get("/images/{image}/{size}", images::show);
    route.patch("/images/{image}", images::update);

    route
        .post("/datasets/{dataset}/invitations", invitations::store)
        .middleware(Throttle::per_minute(20).bucket("invitations"));
    route.delete("/datasets/{dataset}/invitations/{invitation}", invitations::destroy);

    // The same goes for projects.
    route.get("/projects/{project}", projects::show);
    route.patch("/projects/{project}", projects::update);
    route.delete("/projects/{project}", projects::destroy);
    route
        .post("/projects/{project}/members", projects::add_member)
        .middleware(Throttle::per_minute(20).bucket("grants"));
    route.delete("/projects/{project}/members/{member}", projects::remove_member);

    super::uploads::routes(route);
    route
        .get("/versions/{version}/download", downloads::show)
        .middleware(limit_guest_downloads)
        .middleware(CacheHeaders::new().private().no_cache());

    route
        .get("/attachments/{attachment}/download", downloads::attachment)
        .middleware(limit_guest_downloads)
        .middleware(CacheHeaders::new().private().no_cache());

    route.post("/versions/{version}/withdraw", withdrawals::store);
    route.delete("/versions/{version}/withdraw", withdrawals::destroy);

    route.get("/versions/{version}/style", styles::edit);
    route.put("/versions/{version}/style", styles::update);
    route.delete("/versions/{version}/style", styles::destroy);

    route.middleware(limit_guest_tiles).group(|route| {
        route.get("/versions/{version}/raster/{z}/{x}/{y}", tiles::raster);
        route.get("/versions/{version}/vector/{z}/{x}/{y}", tiles::vector);
    });

    // No sign-in in front of these either: a guest gets the 404 of a page that does not exist.
    route.prefix("/admin").middleware(administrators_only).group(|route| {
        route.get("/", admin::show);
        route.get("/accounts", accounts::index);
        route.post("/accounts/{user}/disabled", accounts::disable);
        route.delete("/accounts/{user}/disabled", accounts::enable);
        route.get("/storage", storage::index);
        route.get("/conversions", conversions::index);
    });

    route.fallback(async || laravel::abort(404));
}
