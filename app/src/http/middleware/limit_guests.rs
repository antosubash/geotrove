use std::num::NonZeroU32;

use laravel::auth::Auth;
use laravel::axum::http::header;
use laravel::feature;
use laravel::http::{Next, Response, middleware};
use laravel::prelude::*;
use laravel::rate_limit::Limit;

use super::count_in_turn::count_in_turn;
use crate::models::User;
use crate::policies::Visitor;
use crate::settings;

/// Counts the map tiles and photos that guests ask for. It answers before anything is looked up, so it says nothing about a dataset.
#[middleware]
pub async fn limit_guest_tiles(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let limit = feature::value(settings::guest_tiles).await?;

    limit_guests(limit, "guest-tiles", &auth, request, next).await
}

/// Tiles for programs. A token has a count of its own. Whoever counts as a guest shares that of the pages. A token that
/// does not work counts as in the rest of the API, so that a program with an old one takes nothing from the website.
#[middleware]
pub async fn limit_api_tiles(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let token = auth.token().await?;
    if token.is_none() && request.headers().contains_key(header::AUTHORIZATION) {
        let key = format!("api:ip:{}", request.ip_network());

        return count_in_turn(&key, Limit::per_minute(60), request, next).await;
    }
    if Visitor::of(&auth).await?.account().is_some()
        && let Some(token) = token
    {
        let Some(limit) = feature::value(settings::token_tiles).await? else {
            return Ok(next.run(request).await);
        };
        let key = format!("tiles:token:{}", token.id);

        return count_in_turn(&key, Limit::per_minute(limit.get()), request, next).await;
    }
    let limit = feature::value(settings::guest_tiles).await?;

    limit_guests(limit, "guest-tiles", &auth, request, next).await
}

/// The same for the photos under `/public`, where everyone counts as a guest. Both share one allowance.
#[middleware]
pub async fn limit_public_photos(request: Request, next: Next) -> laravel::Result<Response> {
    let limit = feature::value(settings::guest_tiles).await?;

    by_network(limit, "guest-tiles", request, next).await
}

/// The list of them counts as a download, because it takes far more work.
#[middleware]
pub async fn limit_public_list(request: Request, next: Next) -> laravel::Result<Response> {
    let limit = feature::value(settings::guest_downloads).await?;

    by_network(limit, "guest-downloads", request, next).await
}

/// The same for downloads.
#[middleware]
pub async fn limit_guest_downloads(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let limit = feature::value(settings::guest_downloads).await?;

    limit_guests(limit, "guest-downloads", &auth, request, next).await
}

/// Accounts that count as guests, such as those that are not confirmed, are counted by their network address too, or anyone could raise the limit by making more.
async fn limit_guests(
    limit: Option<NonZeroU32>,
    bucket: &str,
    auth: &Auth<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if limit.is_some() && Visitor::of(auth).await?.account().is_none() {
        by_network(limit, bucket, request, next).await
    } else {
        Ok(next.run(request).await)
    }
}

async fn by_network(
    limit: Option<NonZeroU32>,
    bucket: &str,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(limit) = limit else {
        return Ok(next.run(request).await);
    };
    let key = format!("{bucket}:{}", request.ip_network());

    count_in_turn(&key, Limit::per_minute(limit.get()), request, next).await
}
