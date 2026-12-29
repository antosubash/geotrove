//! Places for work that takes long, so that a few askers cannot keep the whole server busy. Guests have fewer of them
//! together than there are, so that one stays for people with an account. Each person has fewer still.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, timeout_at};

use crate::policies::Visitor;
use crate::services::turns::Turns;

/// Whoever asks for a place: an account, whatever token it uses, or the guests of one network.
pub struct Person {
    key: String,
    is_guest: bool,
}

impl Person {
    pub fn of(visitor: &Visitor, network: &str) -> Self {
        // An account that is not confirmed is a guest, or anyone could take more places by making more.
        match visitor.account() {
            Some(account) => Self {
                key: format!("account:{}", account.id),
                is_guest: false,
            },
            None => Self {
                key: format!("network:{network}"),
                is_guest: true,
            },
        }
    }
}

pub struct Places {
    people: Turns,
    all: Arc<Semaphore>,
    guests: Arc<Semaphore>,
}

/// Given back when dropped.
pub type Place = (
    OwnedSemaphorePermit,
    Option<OwnedSemaphorePermit>,
    Option<OwnedSemaphorePermit>,
);

impl Places {
    pub fn new(at_once: usize, guests_at_once: usize, each_at_once: usize) -> Self {
        Self {
            people: Turns::new(each_at_once),
            all: Arc::new(Semaphore::new(at_once)),
            guests: Arc::new(Semaphore::new(guests_at_once)),
        }
    }

    /// Waits for a place, one of those that this person may have, and for a guest one of those that guests have
    /// together. `None` if none came free in time. Whoever passes no person limits their part in another way.
    pub async fn take(&self, person: Option<&Person>, wait: Duration) -> laravel::Result<Option<Place>> {
        let deadline = Instant::now() + wait;
        // This one first, or someone's many requests would hold the places of guests while they wait.
        let own = match person {
            Some(person) => match timeout_at(deadline, self.people.take(&person.key)).await {
                Ok(place) => Some(place?),
                Err(_) => return Ok(None),
            },
            None => None,
        };
        let guest = match person.is_some_and(|person| person.is_guest) {
            true => match timeout_at(deadline, self.guests.clone().acquire_owned()).await {
                Ok(place) => Some(place?),
                Err(_) => return Ok(None),
            },
            false => None,
        };

        match timeout_at(deadline, self.all.clone().acquire_owned()).await {
            Ok(place) => Ok(Some((place?, own, guest))),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(key: &str, is_guest: bool) -> Person {
        Person {
            key: key.to_owned(),
            is_guest,
        }
    }

    #[tokio::test]
    async fn each_person_leaves_places_for_others() -> laravel::Result<()> {
        let places = Places::new(4, 3, 2);
        let take = async |key, is_guest| {
            places
                .take(Some(&person(key, is_guest)), Duration::from_millis(20))
                .await
        };
        for is_guest in [false, true] {
            let mut own = Vec::new();
            for _ in 0..2 {
                own.push(take("one", is_guest).await?.expect("a place"));
            }
            assert!(take("one", is_guest).await?.is_none());
            assert!(take("other", is_guest).await?.is_some());
            own.pop();
            assert!(take("one", is_guest).await?.is_some());
        }

        Ok(())
    }

    #[tokio::test]
    async fn guests_leave_a_place_free() -> laravel::Result<()> {
        let places = Places::new(4, 3, 4);
        let take = async |is_guest| {
            let key = if is_guest { "guests" } else { "account" };
            places
                .take(Some(&person(key, is_guest)), Duration::from_millis(20))
                .await
        };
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
