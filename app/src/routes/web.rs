use laravel::prelude::*;

use super::{account, accounts, admin, datasets, images, projects, proposals, tokens, uploads, versions};
use crate::http::handlers::{catalog, institute_logo, privacy, welcome};
use crate::services::institute_brand::LOGO;

/// The routes of the pages, by feature. A new feature gets a file of its own and a line here.
pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/privacy", privacy::show);
    route.get(LOGO, institute_logo::show);

    // For everyone: each sees what they may, and a guest sees the public datasets.
    route.get("/catalog", catalog::index);
    route.get("/catalog/outlines", catalog::outlines);

    account::routes(route);
    accounts::routes(route);
    tokens::routes(route);
    proposals::routes(route);
    datasets::routes(route);
    images::routes(route);
    projects::routes(route);
    uploads::routes(route);
    versions::routes(route);
    admin::routes(route);

    route.fallback(async || laravel::abort(404));
}
