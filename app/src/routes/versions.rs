use laravel::http::middleware::CacheHeaders;
use laravel::prelude::*;

use crate::http::handlers::api::questions;
use crate::http::handlers::{
    coordinates, downloads, exports, pictures, releases, rows, styles, tiles, values, withdrawals,
};
use crate::http::middleware::{limit_guest_downloads, limit_guest_tiles};

pub fn routes(route: &mut Router) {
    route
        .get("/versions/{version}/download", downloads::show)
        .middleware(limit_guest_downloads)
        .middleware(CacheHeaders::new().private().no_cache());

    route
        .get("/versions/{version}/download/csv", exports::csv)
        .middleware(limit_guest_downloads)
        .middleware(CacheHeaders::new().private().no_cache());

    route
        .get("/versions/{version}/download/geojson", exports::geojson)
        .middleware(limit_guest_downloads)
        .middleware(CacheHeaders::new().private().no_cache());

    route
        .get("/attachments/{attachment}/download", downloads::attachment)
        .middleware(limit_guest_downloads)
        .middleware(CacheHeaders::new().private().no_cache());

    route.post("/versions/{version}/coordinates", coordinates::store);
    route.post("/versions/{version}/release", releases::store);
    route.post("/versions/{version}/withdraw", withdrawals::store);
    route.delete("/versions/{version}/withdraw", withdrawals::destroy);

    route.get("/versions/{version}/rows", rows::index);
    // An author tries a chart with it.
    route.post("/versions/{version}/summary", questions::summary);
    route
        .get("/versions/{version}/values/{longitude}/{latitude}", values::show)
        .middleware(CacheHeaders::new().private().no_cache());

    route.get("/versions/{version}/style", styles::edit);
    route.put("/versions/{version}/style", styles::update);
    route.delete("/versions/{version}/style", styles::destroy);

    route.middleware(limit_guest_tiles).group(|route| {
        route.get("/versions/{version}/picture", pictures::show);
        route.get("/versions/{version}/raster/{z}/{x}/{y}", tiles::raster);
        route.get("/versions/{version}/vector/{z}/{x}/{y}", tiles::vector);
    });
}
