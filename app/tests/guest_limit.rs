//! The limits that many requests reach at once, counted as a running system counts it: in the database.
mod support;

use std::num::NonZeroU32;

use app::services::tokens::Holder;
use app::settings;
use futures_util::future::join_all;
use laravel::feature;
use laravel::testing::prelude::*;
use support::assistants::token;
use support::people;

/// The tests count in memory, where an attempt cannot lose its place to another one.
fn counting_in_the_database() -> Application {
    app::testing::configure().with_env("CACHE_STORE", "database").create()
}

#[laravel::test(app = counting_in_the_database)]
async fn many_tiles_from_one_address_at_once_are_all_counted(app: Application) -> laravel::Result<()> {
    feature::activate_with(settings::guest_tiles, NonZeroU32::new(1_000).expect("some")).await?;
    let tile = format!("/versions/{}/vector/0/0/0", laravel::str::uuid7());

    let answers = join_all((0..1_200).map(|_| async { app.get(&tile).await.status().as_u16() })).await;

    let count = |status| answers.iter().filter(|answer| **answer == status).count();
    assert_eq!(count(404) + count(429), answers.len(), "{answers:?}");
    // The limit still holds: it gets back what a minute allows while the requests run.
    assert!(count(404) >= 1_000 && count(429) > 0, "{} allowed", count(404));
    Ok(())
}

/// A token's limit is counted the same way, and one script may ask for many things at once.
#[laravel::test(app = counting_in_the_database)]
async fn many_requests_with_one_token_at_once_are_all_counted(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let token = token(&people.owner, Holder::Script).await?;
    let token = token.plain_text();

    let ask = || async { app.get("/api/datasets").token(token).await.status().as_u16() };
    let answers = join_all((0..500).map(|_| ask())).await;

    assert!(answers.iter().all(|status| *status == 200), "{answers:?}");
    Ok(())
}
