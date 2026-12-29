//! Letting requests wait for each other: those that count against one limit, such as all guests behind one address, and
//! the slow work of one person.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, LazyLock};

use laravel::rate_limit::{self, Limit, Quota};
use tokio::sync::{Mutex, OwnedMutexGuard};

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

/// Turns that can take long, one after the other for each key. Two keys never share one, or someone with much slow work
/// would hold up others. Laravel's locks would stay taken when a request is given up.
#[derive(Default)]
pub struct Turns(Mutex<HashMap<String, Arc<Mutex<()>>>>);

impl Turns {
    /// Waits until the turn before is dropped.
    pub async fn take(&self, key: &str) -> OwnedMutexGuard<()> {
        let turn = {
            let mut turns = self.0.lock().await;
            // Those that nobody has or waits for, so that the list holds no more than there are requests.
            turns.retain(|_, turn| Arc::strong_count(turn) > 1);
            Arc::clone(turns.entry(key.to_owned()).or_default())
        };

        turn.lock_owned().await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    #[tokio::test]
    async fn each_key_has_one_turn_at_a_time() {
        let turns = Turns::default();
        let soon = async |key| timeout(Duration::from_millis(20), turns.take(key)).await.ok();
        let first = soon("one").await;
        assert!(first.is_some());
        // Whoever gives up waiting does not keep the turn.
        assert!(soon("one").await.is_none());
        assert!(soon("two").await.is_some());
        drop(first);
        assert!(soon("one").await.is_some());
    }

    #[tokio::test]
    async fn turns_that_nobody_has_are_forgotten() {
        let turns = Turns::default();
        let held = turns.take("held").await;
        for key in ["a", "b", "c"] {
            turns.take(key).await;
        }
        assert_eq!(turns.0.lock().await.len(), 2);
        drop(held);
    }
}
