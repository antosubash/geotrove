use laravel::prelude::*;

use crate::http::handlers::images;

pub fn routes(route: &mut Router) {
    route.get("/datasets/{dataset}/images.geojson", images::index);
    route.get("/images/{image}/original", images::original);
    route.get("/images/{image}/{size}", images::show);
    route.patch("/images/{image}", images::update);
}
