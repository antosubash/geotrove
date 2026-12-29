use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::prelude::*;

use crate::http::handlers::{charts, reviews};

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/reviews", reviews::index);
        });

    // No sign-in in front of these: being sent there would tell a guest that the review exists.
    route.get("/reviews/{review}", reviews::show);
    route.get("/reviews/{review}/charts/{part}", charts::of_review);
    route.post("/reviews/{review}/decision", reviews::decide);
    route.delete("/reviews/{review}", reviews::destroy);
}
