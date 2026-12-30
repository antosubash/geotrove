use laravel::http::middleware::CacheHeaders;
use laravel::prelude::*;

use crate::http::handlers::{charts, embed};
use crate::http::middleware::{framed_anywhere, limit_public_photos};

/// The map of a public dataset, and maps, stories and dashboards for everyone, for websites elsewhere to show in a
/// frame. Like `/public`, it has no session, sets no cookie and looks at no token: everyone gets what a guest
/// gets. So `require_two_step` has nobody to stop here.
pub fn routes(route: &mut Router) {
    route.prefix("/embed").middleware(framed_anywhere).group(|route| {
        route.get("/datasets/{dataset}", embed::show);
        route.get("/presentations/{presentation}", embed::presentation);
        route.get("/presentations/{presentation}/charts/{part}", charts::framed);
        // Tiles and values of its own: those of the pages would start a session for each, without a cookie to keep it.
        route.middleware(limit_public_photos).group(|route| {
            route.get("/versions/{version}/raster/{z}/{x}/{y}", embed::raster);
            route.get("/versions/{version}/vector/{z}/{x}/{y}", embed::vector);
        });
        route
            .get("/versions/{version}/values/{longitude}/{latitude}", embed::values)
            .middleware(CacheHeaders::new().private().no_cache());
    });
}
