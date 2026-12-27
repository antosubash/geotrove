use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::projects;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/projects", projects::index);
            route.post("/projects", projects::store);
        });

    // No sign-in in front of these, for the same reason as for datasets.
    route.get("/projects/{project}", projects::show);
    route.patch("/projects/{project}", projects::update);
    route.delete("/projects/{project}", projects::destroy);
    route
        .post("/projects/{project}/members", projects::add_member)
        .middleware(Throttle::per_minute(20).bucket("grants"));
    route.delete("/projects/{project}/members/{member}", projects::remove_member);
}
