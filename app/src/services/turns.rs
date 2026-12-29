//! Letting requests wait for each other: those that count against one limit, such as all guests behind one address, and
//! the slow work of one person.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, LazyLock};

use laravel::rate_limit::{self, Limit, Quota};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};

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

/// Turns that can take long, only so many at once for each key. Two keys never share one, or someone with much slow work
/// would hold up others. Laravel's locks would stay taken when a request is given up.
pub struct Turns {
    at_once: usize,
    taken: Mutex<HashMap<String, Arc<Semaphore>>>,
}

impl Turns {
    pub fn new(at_once: usize) -> Self {
        Self {
            at_once,
            taken: Mutex::default(),
        }
    }

    /// Waits until one of the turns before is dropped, if there are as many as there may be.
    pub async fn take(&self, key: &str) -> laravel::Result<OwnedSemaphorePermit> {
        let turn = {
            let mut turns = self.taken.lock().await;
            // Those that nobody has or waits for, so that the list holds no more than there are requests.
            turns.retain(|_, turn| Arc::strong_count(turn) > 1);
            let turn = turns
                .entry(key.to_owned())
                .or_insert_with(|| Arc::new(Semaphore::new(self.at_once)));
            Arc::clone(turn)
        };

        Ok(turn.acquire_owned().await?)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    #[tokio::test]
    async fn each_key_has_one_turn_at_a_time() {
        let turns = Turns::new(1);
        let soon = async |key| {
            timeout(Duration::from_millis(20), turns.take(key))
                .await
                .ok()
                .map(|turn| turn.expect("a turn"))
        };
        let first = soon("one").await;
        assert!(first.is_some());
        // Whoever gives up waiting does not keep the turn.
        assert!(soon("one").await.is_none());
        assert!(soon("two").await.is_some());
        drop(first);
        assert!(soon("one").await.is_some());
    }

    #[tokio::test]
    async fn turns_that_nobody_has_are_forgotten() -> laravel::Result<()> {
        let turns = Turns::new(1);
        let held = turns.take("held").await?;
        for key in ["a", "b", "c"] {
            drop(turns.take(key).await?);
        }
        assert_eq!(turns.taken.lock().await.len(), 2);
        drop(held);

        Ok(())
    }
}
