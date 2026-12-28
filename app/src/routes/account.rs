use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::account;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/account", account::show);
            route.patch("/account", account::update);
            // One limit for both, because both tell whether a password is right.
            route
                .middleware(Throttle::per_minute(6).bucket("account-password"))
                .group(|route| {
                    route.put("/account/email", account::update_email);
                    route.put("/account/password", account::update_password);
                });
            route.delete("/account/email", account::cancel_email);
            route.get("/account/email/confirm", account::confirm_email);
        });
}
