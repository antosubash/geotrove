use laravel::axum::http::HeaderValue;
use laravel::http::{Next, Response};
use laravel::prelude::*;
use laravel::rate_limit::Limit;

use crate::services::turns::attempt_in_turn;

/// As `Throttle`, counted with `attempt_in_turn`.
pub(super) async fn count_in_turn(key: &str, limit: Limit, request: Request, next: Next) -> laravel::Result<Response> {
    let quota = attempt_in_turn(key, limit).await?;

    let mut response = next.run(request).await;
    // As `Throttle` does: a limit further in that has less left keeps its headers.
    let headers = response.headers_mut();
    let inner = headers
        .get("x-ratelimit-remaining")
        .and_then(|value| value.to_str().ok()?.parse::<u32>().ok());
    if inner.is_none_or(|inner| inner > quota.remaining()) {
        headers.insert("x-ratelimit-limit", HeaderValue::from(quota.limit()));
        headers.insert("x-ratelimit-remaining", HeaderValue::from(quota.remaining()));
    }

    Ok(response)
}
