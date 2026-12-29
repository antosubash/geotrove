//! OGC API Features, so that programs such as QGIS open a vector file with its attributes. It is part of the API, with
//! the same tokens and limits.

use laravel::prelude::*;

use crate::http::handlers::api::features;

/// Called inside the group of `api.rs` that needs the scope to read.
pub fn routes(route: &mut Router) {
    route.get("/datasets/{dataset}/features", features::landing);
    route.get("/datasets/{dataset}/features/api", features::description);
    route.get("/datasets/{dataset}/features/conformance", features::conformance);
    route.get("/datasets/{dataset}/features/collections", features::collections);
    route.get("/datasets/{dataset}/features/collections/{layer}", features::collection);
    route.get(
        "/datasets/{dataset}/features/collections/{layer}/items",
        features::items,
    );
    route.get(
        "/datasets/{dataset}/features/collections/{layer}/items/{row}",
        features::item,
    );
}
