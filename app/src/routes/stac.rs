//! STAC, a common way to list maps and images by place and time. It is part of the API, with the same tokens and limits.

use laravel::prelude::*;

use crate::http::handlers::api::stac;

/// Called inside the group of `api.rs` that needs the scope to read.
pub fn routes(route: &mut Router) {
    route.get("/stac", stac::landing);
    route.get("/stac/api", stac::description);
    route.get("/stac/conformance", stac::conformance);
    route.get("/stac/collections", stac::collections);
    route.get("/stac/collections/datasets", stac::collection);
    route.get("/stac/collections/datasets/items", stac::items);
    route.get("/stac/collections/datasets/items/{dataset}", stac::item);
    route.get("/stac/search", stac::search);
    // It changes nothing. A search may hold a shape that does not fit in an address.
    route.post("/stac/search", stac::search_sent);
}
