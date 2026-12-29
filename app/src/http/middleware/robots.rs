use laravel::axum::http::header;
use laravel::http::{Next, Request, Response, middleware};

use crate::services::usage;

/// For the access log: search engines are written down as such, and not counted.
#[middleware]
pub async fn mark_robots(request: Request, next: Next) -> Response {
    usage::note_robot(request.header(header::USER_AGENT).unwrap_or_default());

    next.run(request).await
}
