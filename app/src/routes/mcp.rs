use laravel::auth::RequireScopes;
use laravel::http::Method;
use laravel::http::middleware::CacheHeaders;
use laravel::prelude::*;

use crate::http::middleware::{limit_requests, require_two_step};
use crate::mcp;
use crate::services::tokens::READ;

/// Not under `/api` and without a session, so a browser that is signed in counts as a guest here.
///
/// `RequireScopes` and not `Needs`: 401 without a token is how an assistant learns that it needs one.
pub fn routes(route: &mut Router) {
    route
        .middleware(limit_requests)
        .middleware(CacheHeaders::new().private().no_cache())
        .middleware(RequireScopes::all([READ]))
        .middleware(require_two_step)
        .group(|route| {
            // Assistants also try `GET` and `DELETE`, and take 405 to mean that there are no sessions.
            route.on(&[Method::GET, Method::POST, Method::DELETE], "/mcp", mcp::serve);
        });
}
