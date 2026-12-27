use laravel::http::middleware::{LimitBody, Timeout};
use laravel::prelude::*;

use crate::http::handlers::uploads;
use crate::services::large_files::PART_SIZE;

/// The same for pages and for the API.
pub fn routes(route: &mut Router) {
    route.post("/datasets/{dataset}/versions", uploads::store);
    route.get("/versions/{version}/parts", uploads::index);
    route
        .put("/versions/{version}/parts/{number}", uploads::update)
        .middleware(LimitBody::bytes(PART_SIZE as usize))
        .middleware(Timeout::after(1.hours()));
    route
        .post("/versions/{version}/complete", uploads::complete)
        .middleware(Timeout::after(15.minutes()));
    route
        .delete("/versions/{version}/upload", uploads::destroy)
        .middleware(Timeout::after(5.minutes()));
}
