use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::prelude::*;

use crate::http::handlers::proposals;

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/proposals", proposals::index);
            route.get("/proposals/{proposal}", proposals::show);
            route.post("/proposals/{proposal}/confirm", proposals::confirm);
            route.delete("/proposals/{proposal}", proposals::destroy);
        });
}
