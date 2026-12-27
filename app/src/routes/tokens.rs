use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::tokens;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/tokens", tokens::index);
            route
                .post("/tokens", tokens::store)
                .middleware(Throttle::per_minute(12).bucket("tokens"));
            route.delete("/tokens/{token}", tokens::destroy);
        });
}
