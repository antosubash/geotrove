use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::reports;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/reports", reports::index);
            route.get("/reports/mine", reports::mine);
        });

    // No sign-in in front of these: being sent there would tell a guest that the photo exists.
    route
        .post("/images/{image}/reports", reports::store)
        .middleware(Throttle::per_minute(10).bucket("reports"));
    route.post("/reports/{report}/decision", reports::decide);
}
