use laravel::prelude::*;

use crate::http::handlers::public;
use crate::http::middleware::{limit_public_list, limit_public_photos};

/// For maps and websites elsewhere, which may read these addresses. They have no session and look at no token: everyone
/// gets what a guest gets. So `require_two_step` has nobody to stop here.
pub fn routes(route: &mut Router) {
    route.prefix("/public").group(|route| {
        route
            .get("/images.geojson", public::images)
            .middleware(limit_public_list);
        route
            .get("/images/{image}/{size}", public::image)
            .middleware(limit_public_photos);
    });
}
