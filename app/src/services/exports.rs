//! Writes a layer of a vector file as CSV or GeoJSON while it is downloaded. It does not check access: ask only after
//! the policy has allowed it, and check again while the pieces are sent.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use geotrove_tables::{ExportAsked, Line, Question};
use laravel::axum::body::Bytes;
use laravel::container::{Inject, singleton};
use laravel::feature;
use laravel::lang;
use laravel::str::Uuid;
use laravel::stream::{Stream, try_stream};
use serde_json::Value;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::time::{Instant, timeout};

use crate::models::DatasetVersion;
use crate::policies::Visitor;
use crate::services::large_files::{LargeFiles, PART_SIZE};
use crate::services::questions::{self, Asking};
use crate::settings;

/// Each download keeps a processor busy, and may take memory up to `geotrove_tables::MOST_MEMORY`.
const AT_ONCE: usize = 3;
/// How many of those people without a confirmed account may have together, so that one place stays for the others.
const GUESTS_AT_ONCE: usize = 2;

/// Every minute of a download has to take at least this many bytes a second on average. So a long one is not cut off,
/// and nobody holds a place by taking a little now and then, also not after a fast start.
const SLOWEST: u64 = 32 << 10;
const WINDOW: Duration = Duration::from_secs(60);

/// A download ends if no piece of it is taken for this long, so that nobody keeps a place without using it.
pub(super) const IDLE: Duration = Duration::from_secs(60);

pub struct Exports {
    places: Arc<Semaphore>,
    guests: Arc<Semaphore>,
    askers: Arc<Mutex<HashSet<String>>>,
}

#[singleton]
async fn exports() -> laravel::Result<Exports> {
    Ok(Exports {
        places: Arc::new(Semaphore::new(AT_ONCE)),
        guests: Arc::new(Semaphore::new(GUESTS_AT_ONCE)),
        askers: Arc::default(),
    })
}

/// One of the places, which nobody else of the same asker may have.
struct Place {
    _permit: OwnedSemaphorePermit,
    _guest: Option<OwnedSemaphorePermit>,
    askers: Arc<Mutex<HashSet<String>>>,
    asker: String,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut askers = self.askers.lock().unwrap_or_else(PoisonError::into_inner);
        askers.remove(&self.asker);
    }
}

/// The pieces of one file. `Ok(None)` says that it is whole: without that, it broke off.
pub type Pieces = mpsc::Receiver<laravel::Result<Option<Bytes>>>;

impl Exports {
    fn place(&self, asker: String, is_guest: bool) -> laravel::Result<Place> {
        let busy = || {
            laravel::abort_with(
                429,
                lang::get!("Geotrove is busy with other downloads. Try again in a minute."),
            )
        };
        let guest = is_guest
            .then(|| self.guests.clone().try_acquire_owned())
            .transpose()
            .map_err(|_| busy())?;
        let permit = self.places.clone().try_acquire_owned().map_err(|_| busy())?;
        let mut askers = self.askers.lock().unwrap_or_else(PoisonError::into_inner);
        if !askers.insert(asker.clone()) {
            return Err(laravel::abort_with(
                429,
                lang::get!("Wait until your other download of this kind has finished."),
            ));
        }
        Ok(Place {
            _permit: permit,
            _guest: guest,
            askers: self.askers.clone(),
            asker,
        })
    }

    pub async fn start(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        asked: ExportAsked,
        asker: String,
        is_guest: bool,
    ) -> laravel::Result<Pieces> {
        let key = version.table_key(questions::layer_of(version, asked.layer)?);
        let seconds = feature::value(settings::export_seconds).await?;
        let seconds: u64 = seconds.unwrap_or(settings::EXPORT_SECONDS).get().into();
        let place = self.place(asker, is_guest)?;
        let id = version.id;
        let asking = Asking::start(&files, &key, seconds, Question::Export(asked))
            .await?
            .ok_or_else(|| broke_off(id))?;
        let (pieces, taken) = mpsc::channel(2);

        // A task of its own, so that it ends on time also when the browser takes nothing.
        tokio::spawn(async move {
            let _place = place;
            let work = write(files, id, asking, &pieces, |_| Ok(None));
            match timeout(Duration::from_secs(seconds), work).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    laravel::report(laravel::Error::msg(format!("the export of version {id}: {error}")));
                    // Nobody may be there to tell.
                    let _ = pieces.send_timeout(Err(broke_off(id)), IDLE).await;
                }
                // Dropping the channel says that the file is not whole.
                Err(_) => {}
            }
        });

        Ok(taken)
    }
}

/// Passes on the pieces that a process writes. `end` gets its answer, and may add a last piece. `Ok(None)` then says
/// that all of it came.
pub(super) async fn write(
    files: Inject<LargeFiles>,
    id: laravel::str::Uuid,
    mut asking: Asking,
    pieces: &mpsc::Sender<laravel::Result<Option<Bytes>>>,
    end: impl FnOnce(Value) -> laravel::Result<Option<Bytes>>,
) -> laravel::Result<()> {
    let (mut since, mut taken) = (Instant::now(), 0);
    let mut end = Some(end);
    loop {
        let piece = match asking.next(&files).await? {
            Some(Line::Piece(text)) => Some(Bytes::from(text)),
            Some(Line::Answer(answer)) => {
                let last = end.take().map(|end| end(answer)).transpose()?.flatten();
                if let Some(last) = last
                    && pieces.send_timeout(Ok(Some(last)), IDLE).await.is_err()
                {
                    return Ok(());
                }
                None
            }
            Some(Line::Failed(error)) => return Err(laravel::Error::msg(error)),
            _ => return Err(broke_off(id)),
        };
        let last = piece.is_none();
        let ran = since.elapsed();
        if ran > WINDOW {
            // Too slow is no fault of the server. Leaving without `None` says that the file is not whole.
            if taken / ran.as_secs() < SLOWEST {
                return Ok(());
            }
            (since, taken) = (Instant::now(), 0);
        }
        taken += piece.as_ref().map_or(0, |piece| piece.len() as u64);
        if pieces.send_timeout(Ok(piece), IDLE).await.is_err() || last {
            return Ok(());
        }
    }
}

fn broke_off(id: laravel::str::Uuid) -> laravel::Error {
    laravel::Error::msg(format!("the export of version {id} broke off"))
}

/// Sends the pieces, and checks access before each further part. A file that is not whole ends in an error, so that
/// the browser does not take it for one.
pub fn contents(
    first: Option<Bytes>,
    mut pieces: Pieces,
    visitor: Visitor,
    version_id: Uuid,
) -> impl Stream<Item = laravel::Result<Bytes>> + Send + 'static {
    try_stream! {
        let (mut piece, mut sent, mut checked) = (first, 0, 0);
        while let Some(bytes) = piece {
            if sent >= checked {
                DatasetVersion::still_served(&visitor, version_id).await?;
                checked += PART_SIZE;
            }
            sent += bytes.len() as u64;
            yield bytes;
            piece = pieces.recv().await.unwrap_or_else(|| Err(laravel::Error::msg("the pieces broke off")))?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_asker_has_one_place_and_guests_leave_one_free() {
        // A refusal is in the reader's language, which only the application knows.
        crate::app::create().scope(async || check_places()).await;
    }

    fn check_places() {
        let exports = Exports {
            places: Arc::new(Semaphore::new(AT_ONCE)),
            guests: Arc::new(Semaphore::new(GUESTS_AT_ONCE)),
            askers: Arc::default(),
        };
        let place = |asker: &str, is_guest| exports.place(asker.to_owned(), is_guest).map_err(drop);
        let first = place("a", true);
        assert!(first.is_ok());
        assert!(place("a", true).is_err());
        let second = place("b", true);
        assert!(second.is_ok());
        assert!(place("c", true).is_err());
        let third = place("d", false);
        assert!(third.is_ok());
        assert!(place("e", false).is_err());
        drop(first);
        assert!(place("c", true).is_ok());
    }
}
