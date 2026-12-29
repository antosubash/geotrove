//! Maps for programs such as QGIS: a WMTS description of each raster, and the tiles it names. It is part of the API, with
//! the same tokens, but with limits of its own, because one map asks for hundreds of tiles.

use laravel::http::middleware::CacheHeaders;
use laravel::prelude::*;

use crate::http::handlers::{api::maps, tiles};
use crate::http::middleware::{Needs, limit_api_tiles, require_two_step};
use crate::services::tokens::READ;

/// Called outside the group of `api.rs` with the limit for requests.
pub fn routes(route: &mut Router) {
    route
        // First, so that guessed tokens are counted too.
        .middleware(limit_api_tiles)
        .middleware(CacheHeaders::new().private().no_cache())
        .middleware(require_two_step)
        .group(|route| {
            route.middleware(Needs(READ)).group(|route| {
                route.get("/datasets/{dataset}/wmts", maps::wmts);
                route.get("/versions/{version}/raster/{z}/{x}/{y}", tiles::raster);
                route.get("/versions/{version}/vector/{z}/{x}/{y}", tiles::vector);
            });
        });
}
