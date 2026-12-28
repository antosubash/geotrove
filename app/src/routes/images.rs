use laravel::prelude::*;

use crate::http::handlers::{checks, images};
use crate::http::middleware::limit_guest_tiles;

pub fn routes(route: &mut Router) {
    route.get("/datasets/{dataset}/check", checks::index);
    route.patch("/datasets/{dataset}/originals", checks::keep_originals);
    route.post("/images/{image}/check", checks::store);
    route.post("/images/{image}/areas", checks::cover);
    route.post("/images/{image}/withhold", checks::withhold);
    route.delete("/images/{image}/withhold", checks::show_again);
    route.get("/images/{image}/original", images::original);
    route.middleware(limit_guest_tiles).group(|route| {
        route.get("/datasets/{dataset}/images.geojson", images::index);
        route.get("/images/{image}/{size}", images::show);
    });
    route.patch("/images/{image}", images::update);
    route.delete("/images/{image}", checks::destroy);
}
