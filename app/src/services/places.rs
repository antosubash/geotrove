//! Places for work that takes long, so that a few askers cannot keep the whole server busy. Guests have fewer of them
//! together than there are, so that one stays for people with an account.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, timeout_at};

pub struct Places {
    all: Arc<Semaphore>,
    guests: Arc<Semaphore>,
}

/// Given back when dropped.
pub type Place = (OwnedSemaphorePermit, Option<OwnedSemaphorePermit>);

impl Places {
    pub fn new(at_once: usize, guests_at_once: usize) -> Self {
        Self {
            all: Arc::new(Semaphore::new(at_once)),
            guests: Arc::new(Semaphore::new(guests_at_once)),
        }
    }

    /// Waits for a place, and for a guest for one of those that guests have together. `None` if none came free in time.
    pub async fn take(&self, is_guest: bool, wait: Duration) -> laravel::Result<Option<Place>> {
        let deadline = Instant::now() + wait;
        let guest = match is_guest {
            true => match timeout_at(deadline, self.guests.clone().acquire_owned()).await {
                Ok(place) => Some(place?),
                Err(_) => return Ok(None),
            },
            false => None,
        };

        match timeout_at(deadline, self.all.clone().acquire_owned()).await {
            Ok(place) => Ok(Some((place?, guest))),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn guests_leave_a_place_free() -> laravel::Result<()> {
        let places = Places::new(4, 3);
        let take = async |is_guest| places.take(is_guest, Duration::from_millis(20)).await;
        let mut guests = Vec::new();
        for _ in 0..3 {
            guests.push(take(true).await?.expect("a place"));
        }
        assert!(take(true).await?.is_none());
        let other = take(false).await?.expect("the place that guests leave");
        assert!(take(false).await?.is_none());
        drop((other, guests.pop()));
        assert!(take(true).await?.is_some());

        Ok(())
    }
}
