use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::{CacheHeaders, Throttle};
use laravel::prelude::*;

use super::{features, maps, stac, uploads};
use crate::http::handlers::api::{datasets, grants, presentations, questions, versions};
use crate::http::handlers::{downloads, presentations as pages};
use crate::http::middleware::{Needs, limit_guest_downloads, limit_requests, require_two_step};
use crate::services::tokens::{READ, SHARE, WRITE};

/// Laravel puts `/api` in front of each address. Every route is in a group that names the scope it
/// needs, which is checked before anything is looked up.
pub fn routes(route: &mut Router) {
    maps::routes(route);

    route
        .middleware(limit_requests)
        .middleware(CacheHeaders::new().private().no_cache())
        .middleware(require_two_step)
        .group(|route| {
            route.middleware(Needs(READ)).group(|route| {
                route.get("/datasets", datasets::index);
                route.get("/datasets/{dataset}", datasets::show);
                route.get("/datasets/{dataset}/grants", grants::index);
                route.get("/versions/{version}", versions::show);
                // They change nothing. A question does not fit in an address, and may hold what logs should not keep.
                route.post("/versions/{version}/rows", questions::rows);
                route.post("/versions/{version}/summary", questions::summary);
                route.post("/versions/{version}/values", questions::values);
                route
                    .get("/versions/{version}/download", downloads::show)
                    .middleware(limit_guest_downloads);
                route.get("/presentations", presentations::index);
                route.get("/presentations/{presentation}", presentations::show);
                route.get("/presentations/{presentation}/draft", presentations::draft);
                stac::routes(route);
                features::routes(route);
            });

            route.middleware(Needs(WRITE)).group(|route| {
                route
                    .post("/datasets", datasets::store)
                    .middleware(Authenticate)
                    .middleware(RequireVerifiedEmail);
                route.patch("/datasets/{dataset}", datasets::update);
                route.post("/versions/{version}/release", versions::release);
                uploads::routes(route);
                route
                    .post("/presentations", presentations::store)
                    .middleware(Authenticate)
                    .middleware(RequireVerifiedEmail);
                // The same as the page's: it answers with JSON and reads the body as it came.
                route.put("/presentations/{presentation}/draft", pages::draft);
            });

            route.middleware(Needs(SHARE)).group(|route| {
                // The same count as the page, for all of a person's tokens together: the answer says
                // whether an address has an account.
                route
                    .post("/datasets/{dataset}/grants", grants::store)
                    .middleware(Throttle::per_minute(20).bucket("grants"));
                route.delete("/datasets/{dataset}/grants/{grant}", grants::destroy);
                // What others get of a map is for a person to decide, so no assistant's token reaches these.
                route.post("/presentations/{presentation}/publish", presentations::publish);
                route.delete("/presentations/{presentation}/publish", presentations::take_down);
                route.delete("/presentations/{presentation}", presentations::destroy);
            });
        });
}
