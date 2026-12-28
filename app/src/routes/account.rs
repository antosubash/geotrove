use laravel::auth::{Authenticate, RequirePassword, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{account, two_step};
use crate::http::middleware::require_two_step;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/account", account::show);
            route.patch("/account", account::update);
            route.put("/account/emails", account::update_emails);
            // One limit for all three and for `/confirm-password`, because all tell whether a password is right.
            route
                .middleware(Throttle::per_minute(6).bucket("account-password"))
                .group(|route| {
                    route.put("/account/email", account::update_email);
                    route.put("/account/password", account::update_password);
                    route.delete("/account", account::destroy);
                });
            route.delete("/account/email", account::cancel_email);
            route.get("/account/email/confirm", account::confirm_email);

            // Shorter than the three hours that Laravel allows, for a browser that someone left open.
            route
                .middleware(RequirePassword::within(15.minutes()))
                .without_middleware::<require_two_step>()
                .group(|route| {
                    route.get("/account/two-step", two_step::show);
                    route.post("/account/two-step", two_step::store);
                    route.delete("/account/two-step", two_step::destroy);
                    route.post("/account/two-step/confirm", two_step::confirm);
                    route.post("/account/two-step/recovery-codes", two_step::renew_codes);
                });
        });
}
