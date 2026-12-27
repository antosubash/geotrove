use std::num::NonZeroU32;

use laravel::auth::{Auth, MustVerifyEmail};
use laravel::feature;
use laravel::http::middleware::Throttle;
use laravel::http::{Middleware, Next, Response, middleware};
use laravel::prelude::*;

use crate::models::User;
use crate::settings;

/// Counts the map tiles that guests ask for. It answers before anything is looked up, so it says nothing about a dataset.
#[middleware]
pub async fn limit_guest_tiles(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let limit = feature::value(settings::guest_tiles).await?;

    limit_guests(limit, "guest-tiles", &auth, request, next).await
}

/// The same for downloads.
#[middleware]
pub async fn limit_guest_downloads(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let limit = feature::value(settings::guest_downloads).await?;

    limit_guests(limit, "guest-downloads", &auth, request, next).await
}

/// Accounts that are not confirmed count by their network address too, or anyone could raise the limit by making more.
async fn limit_guests(
    limit: Option<NonZeroU32>,
    bucket: &str,
    auth: &Auth<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let is_confirmed = auth.user().await?.is_some_and(|user| user.has_verified_email());
    match limit {
        Some(limit) if !is_confirmed => {
            let network = request.ip_network();
            Throttle::per_minute(limit.get())
                .bucket(bucket)
                .by(network)
                .handle(request, next)
                .await
        }
        _ => Ok(next.run(request).await),
    }
}
