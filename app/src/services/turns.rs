//! Counting against a limit that many requests may reach at the same time, such as all guests
//! behind one address.

use std::hash::{BuildHasher, RandomState};
use std::sync::LazyLock;

use laravel::rate_limit::{self, Limit, Quota};
use tokio::sync::Mutex;

/// As `rate_limit::attempt`, one attempt for a key after the other. Laravel counts with compare and
/// swap and gives up after 100 lost tries, so attempts that are counted at once would end in 500.
/// The turns are those of this process; the system runs one app.
pub async fn attempt_in_turn(key: &str, limit: Limit) -> laravel::Result<Quota> {
    // A fixed number of locks, so that addresses cannot make the list grow. Two keys that share
    // one only wait for each other.
    static TURNS: LazyLock<(RandomState, [Mutex<()>; 64])> =
        LazyLock::new(|| (RandomState::new(), std::array::from_fn(|_| Mutex::new(()))));

    // Whoever is over the limit writes nothing, so need not wait, nor make others wait.
    rate_limit::check(key, limit).await??;

    let (hasher, turns) = &*TURNS;
    let _turn = turns[hasher.hash_one(key) as usize % turns.len()].lock().await;

    Ok(rate_limit::attempt(key, limit).await??)
}
