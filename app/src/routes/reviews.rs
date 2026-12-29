use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::prelude::*;

use crate::http::handlers::reviews;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/reviews", reviews::index);
        });

    // No sign-in in front of these: being sent there would tell a guest that the review exists.
    route.post("/reviews/{review}/decision", reviews::decide);
    route.delete("/reviews/{review}", reviews::destroy);
}
