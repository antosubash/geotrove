use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::access_requests;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/access-requests", access_requests::index);
        });

    // No sign-in in front of these: being sent there would tell a guest that the dataset or the request exists.
    route
        .post("/datasets/{dataset}/access-requests", access_requests::store)
        .middleware(Throttle::per_minute(10).bucket("access-requests"));
    route.post("/access-requests/{request}/decision", access_requests::decide);
    route.delete("/access-requests/{request}", access_requests::destroy);
}
