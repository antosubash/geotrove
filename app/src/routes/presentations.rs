use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::prelude::*;

use crate::http::handlers::{charts, presentations};

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/presentations", presentations::index);
            route.post("/presentations", presentations::store);
        });

    // No sign-in in front of these, for the same reason as for datasets.
    route.get("/presentations/{presentation}", presentations::show);
    route.delete("/presentations/{presentation}", presentations::destroy);
    route.get("/presentations/{presentation}/charts/{part}", charts::show);
    route.get("/presentations/{presentation}/edit", presentations::edit);
    route.put("/presentations/{presentation}/draft", presentations::draft);
    route.put("/presentations/{presentation}/assistants", presentations::assistants);
    route.get("/presentations/{presentation}/publish", presentations::confirm);
    route.post("/presentations/{presentation}/publish", presentations::publish);
    route.delete("/presentations/{presentation}/publish", presentations::take_down);
}
