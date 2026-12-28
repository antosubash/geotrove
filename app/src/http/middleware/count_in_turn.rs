use std::hash::{BuildHasher, RandomState};
use std::sync::LazyLock;

use laravel::axum::http::HeaderValue;
use laravel::http::{Next, Response};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use tokio::sync::Mutex;

/// As `Throttle`, for a limit that many requests may reach at the same time, such as all guests
/// behind one address. Laravel counts with compare and swap and gives up after 100 lost tries, so
/// requests that are counted at once would end in 500. Here they take turns.
pub(super) async fn count_in_turn(key: &str, limit: Limit, request: Request, next: Next) -> laravel::Result<Response> {
    // A fixed number of locks, so that addresses cannot make the list grow. Two keys that share
    // one only wait for each other.
    static TURNS: LazyLock<(RandomState, [Mutex<()>; 64])> =
        LazyLock::new(|| (RandomState::new(), std::array::from_fn(|_| Mutex::new(()))));

    let (hasher, turns) = &*TURNS;
    let quota = {
        let _turn = turns[hasher.hash_one(key) as usize % turns.len()].lock().await;
        rate_limit::attempt(key, limit).await??
    };

    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert("x-ratelimit-limit", HeaderValue::from(quota.limit()));
    headers.insert("x-ratelimit-remaining", HeaderValue::from(quota.remaining()));
    Ok(response)
}
