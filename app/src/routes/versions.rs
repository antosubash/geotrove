use laravel::http::middleware::CacheHeaders;
use laravel::prelude::*;

use crate::http::handlers::{downloads, styles, tiles, withdrawals};

pub fn routes(route: &mut Router) {
    route
        .get("/versions/{version}/download", downloads::show)
        .middleware(CacheHeaders::new().private().no_cache());

    route
        .get("/attachments/{attachment}/download", downloads::attachment)
        .middleware(CacheHeaders::new().private().no_cache());

    route.post("/versions/{version}/withdraw", withdrawals::store);
    route.delete("/versions/{version}/withdraw", withdrawals::destroy);

    route.get("/versions/{version}/style", styles::edit);
    route.put("/versions/{version}/style", styles::update);
    route.delete("/versions/{version}/style", styles::destroy);

    route.get("/versions/{version}/raster/{z}/{x}/{y}", tiles::raster);
    route.get("/versions/{version}/vector/{z}/{x}/{y}", tiles::vector);
}
