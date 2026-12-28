//! Writes a layer of a vector file as CSV or GeoJSON while it is downloaded. It does not check access: ask only after
//! the policy has allowed it, and check again while the pieces are sent.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use geotrove_tables::{ExportAsked, Line, Question};
use laravel::axum::body::Bytes;
use laravel::container::{Inject, singleton};
use laravel::feature;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::time::timeout;

use crate::models::DatasetVersion;
use crate::services::large_files::LargeFiles;
use crate::services::questions::{self, Asking};
use crate::settings;

/// Each download keeps a processor busy, and may take memory up to `geotrove_tables::MOST_MEMORY`.
const AT_ONCE: usize = 2;

/// A download ends if no piece of it is taken for this long, so that nobody keeps a place without using it.
const IDLE: Duration = Duration::from_secs(60);

pub struct Exports {
    places: Arc<Semaphore>,
    askers: Arc<Mutex<HashSet<String>>>,
}

#[singleton]
async fn exports() -> laravel::Result<Exports> {
    Ok(Exports {
        places: Arc::new(Semaphore::new(AT_ONCE)),
        askers: Arc::default(),
    })
}

/// One of the places, which nobody else of the same asker may have.
struct Place {
    _permit: OwnedSemaphorePermit,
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
    fn place(&self, asker: String) -> laravel::Result<Place> {
        let busy = || laravel::abort_with(429, "Geotrove is busy with other downloads. Try again in a minute.");
        let permit = self.places.clone().try_acquire_owned().map_err(|_| busy())?;
        let mut askers = self.askers.lock().unwrap_or_else(PoisonError::into_inner);
        if !askers.insert(asker.clone()) {
            return Err(laravel::abort_with(
                429,
                "Wait until your other download of this kind has finished.",
            ));
        }
        Ok(Place {
            _permit: permit,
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
    ) -> laravel::Result<Pieces> {
        let key = version.table_key(questions::layer_of(version, asked.layer)?);
        let seconds = feature::value(settings::export_seconds).await?;
        let seconds: u64 = seconds.unwrap_or(settings::EXPORT_SECONDS).get().into();
        let place = self.place(asker)?;
        let id = version.id;
        let asking = Asking::start(&files, &key, seconds, Question::Export(asked))
            .await?
            .ok_or_else(|| broke_off(id))?;
        let (pieces, taken) = mpsc::channel(2);

        // A task of its own, so that it ends on time also when the browser takes nothing.
        tokio::spawn(async move {
            let _place = place;
            let work = write(files, id, asking, &pieces);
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

async fn write(
    files: Inject<LargeFiles>,
    id: laravel::str::Uuid,
    mut asking: Asking,
    pieces: &mpsc::Sender<laravel::Result<Option<Bytes>>>,
) -> laravel::Result<()> {
    loop {
        let piece = match asking.next(&files).await? {
            Some(Line::Piece(text)) => Some(Bytes::from(text)),
            Some(Line::Answer(_)) => None,
            Some(Line::Failed(error)) => return Err(laravel::Error::msg(error)),
            _ => return Err(broke_off(id)),
        };
        let last = piece.is_none();
        if pieces.send_timeout(Ok(piece), IDLE).await.is_err() || last {
            return Ok(());
        }
    }
}

fn broke_off(id: laravel::str::Uuid) -> laravel::Error {
    laravel::Error::msg(format!("the export of version {id} broke off"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_asker_has_one_place_and_there_are_two() {
        let exports = Exports {
            places: Arc::new(Semaphore::new(AT_ONCE)),
            askers: Arc::default(),
        };
        let first = exports.place("a".to_owned()).map_err(drop);
        assert!(first.is_ok());
        assert!(exports.place("a".to_owned()).is_err());
        let second = exports.place("b".to_owned()).map_err(drop);
        assert!(second.is_ok());
        assert!(exports.place("c".to_owned()).is_err());
        drop(first);
        assert!(exports.place("c".to_owned()).is_ok());
    }
}
