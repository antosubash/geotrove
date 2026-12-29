use laravel::auth::{Auth, RequireScopes};
use laravel::axum::http::header;
use laravel::http::{Middleware, Next, Response, middleware};
use laravel::prelude::*;
use laravel::rate_limit::Limit;

use super::count_in_turn::count_in_turn;
use crate::models::User;

/// The scope that a token needs for a route. A bad token gets 401, and one without the scope 403.
///
/// A request without a token goes on as a guest's: like a stranger, a guest gets 404 for a hidden
/// dataset, where `RequireScopes` alone would answer 401.
pub struct Needs(pub &'static str);

impl Middleware for Needs {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if request.headers().contains_key(header::AUTHORIZATION) {
            RequireScopes::all([self.0]).handle(request, next).await
        } else {
            Ok(next.run(request).await)
        }
    }
}

/// The count and limit of requests without a working token.
pub(super) fn by_address(request: &Request) -> (String, Limit) {
    (format!("api:ip:{}", request.ip_network()), Limit::per_minute(60))
}

/// Each token has a limit of its own, so that one busy script does not stop the others. Requests
/// without a working token count by their network address.
#[middleware]
pub async fn limit_requests(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let (key, limit) = match auth.token().await? {
        Some(token) => (format!("api:token:{}", token.id), Limit::per_minute(600)),
        None => by_address(&request),
    };

    count_in_turn(&key, limit, request, next).await
}
