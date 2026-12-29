use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::{CacheHeaders, Throttle};
use laravel::prelude::*;

use super::{features, maps, stac, uploads};
use crate::http::handlers::api::{datasets, grants, questions, versions};
use crate::http::handlers::downloads;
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
            });

            route.middleware(Needs(SHARE)).group(|route| {
                // The same count as the page, for all of a person's tokens together: the answer says
                // whether an address has an account.
                route
                    .post("/datasets/{dataset}/grants", grants::store)
                    .middleware(Throttle::per_minute(20).bucket("grants"));
                route.delete("/datasets/{dataset}/grants/{grant}", grants::destroy);
            });
        });
}
