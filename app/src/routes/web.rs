use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::prelude::*;

use super::{
    access_requests, account, accounts, admin, datasets, images, presentations, projects, proposals, reports, reviews,
    tokens, uploads, versions,
};
use crate::http::handlers::{catalog, catalog_questions, help, institute_logo, language, privacy, welcome};
use crate::http::middleware::require_two_step;
use crate::services::institute_brand::LOGO;

/// The routes of the pages, by feature. A new feature gets a file of its own and a line here.
pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    // Also for those who must first set up two-step sign-in: it says what is stored about them already.
    route
        .get("/privacy", privacy::show)
        .without_middleware::<require_two_step>();
    // Also for someone who has yet to set up two-step sign-in, and may need to ask how.
    route.get("/help", help::show).without_middleware::<require_two_step>();
    route.get(LOGO, institute_logo::show);
    // For guests too, and for those who must first set up two-step sign-in, who need to read how.
    route
        .put("/language", language::update)
        .without_middleware::<require_two_step>();

    // For everyone: each sees what they may, and a guest sees the public datasets.
    route.get("/catalog", catalog::index);
    route.get("/catalog/outlines", catalog::outlines);
    // Asking costs the institute money, so only for people it knows.
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.post("/catalog/question", catalog_questions::store);
        });

    account::routes(route);
    accounts::routes(route);
    tokens::routes(route);
    proposals::routes(route);
    datasets::routes(route);
    access_requests::routes(route);
    images::routes(route);
    reports::routes(route);
    reviews::routes(route);
    projects::routes(route);
    presentations::routes(route);
    uploads::routes(route);
    versions::routes(route);
    admin::routes(route);

    route.fallback(async || laravel::abort(404));
}
