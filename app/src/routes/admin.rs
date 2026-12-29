use laravel::prelude::*;

use crate::http::handlers::admin::{self, accounts, conversions, datasets, groups, reports, settings, storage};
use crate::http::handlers::usage;
use crate::http::middleware::administrators_only;

pub fn routes(route: &mut Router) {
    // No sign-in in front of these either: a guest gets the 404 of a page that does not exist.
    route.prefix("/admin").middleware(administrators_only).group(|route| {
        route.get("/", admin::show);
        route.get("/accounts", accounts::index);
        route.post("/accounts/{user}/disabled", accounts::disable);
        route.delete("/accounts/{user}/disabled", accounts::enable);
        route.put("/accounts/{user}/storage-limit", accounts::limit_storage);
        route.get("/datasets", datasets::index);
        route.patch("/datasets/{dataset}/owner", datasets::change_owner);
        route.post("/datasets/{dataset}/openings", datasets::open);
        route.get("/groups", groups::index);
        route.post("/groups", groups::store);
        route.get("/groups/{group}", groups::show);
        route.patch("/groups/{group}", groups::update);
        route.delete("/groups/{group}", groups::destroy);
        route.post("/groups/{group}/members", groups::add_member);
        route.delete("/groups/{group}/members/{user}", groups::remove_member);
        route.get("/reports", reports::index);
        route.get("/reports/{report}/image", reports::image);
        route.post("/reports/{report}/decision", reports::decide);
        route.get("/storage", storage::index);
        route.get("/usage", usage::all);
        route.get("/conversions", conversions::index);
        route.get("/settings", settings::index);
        route.post("/settings/institute_logo", settings::store_logo);
        route.patch("/settings/{name}", settings::update);
        route.delete("/settings/{name}", settings::destroy);
    });
}
