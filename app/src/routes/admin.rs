use laravel::prelude::*;

use crate::http::handlers::admin::{self, accounts, conversions, settings, storage};
use crate::http::middleware::administrators_only;

pub fn routes(route: &mut Router) {
    // No sign-in in front of these either: a guest gets the 404 of a page that does not exist.
    route.prefix("/admin").middleware(administrators_only).group(|route| {
        route.get("/", admin::show);
        route.get("/accounts", accounts::index);
        route.post("/accounts/{user}/disabled", accounts::disable);
        route.delete("/accounts/{user}/disabled", accounts::enable);
        route.put("/accounts/{user}/storage-limit", accounts::limit_storage);
        route.get("/storage", storage::index);
        route.get("/conversions", conversions::index);
        route.get("/settings", settings::index);
        route.post("/settings/institute_logo", settings::store_logo);
        route.patch("/settings/{name}", settings::update);
        route.delete("/settings/{name}", settings::destroy);
    });
}
