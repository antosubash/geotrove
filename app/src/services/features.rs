//! The shapes of a vector file, for programs such as QGIS. It does not check access: ask only after the policy has
//! allowed it, and check again while the shapes are sent.
//!
//! The files are read in a process of its own, as for the attribute tables. The shapes come in pieces, so that the
//! server holds no answer as a whole. A reader who is gone, or slower than an export allows, loses the place.

use std::time::Duration;

use geotrove_features::{Asked, Task, position_of};
use laravel::axum::body::Bytes;
use laravel::container::{Inject, singleton};
use laravel::feature;
use laravel::lang;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::models::{DatasetVersion, Meta};
use crate::services::exports::{self, Pieces};
use crate::services::large_files::LargeFiles;
use crate::services::places::{Person, Places};
use crate::services::questions::{Asking, size_of};
use crate::settings;

/// The argument with which the server's own program reads shapes and ends.
pub const ANSWER_FEATURES: &str = "answer-features";

/// Each request may take one processor, and memory up to `geotrove_tables::MOST_MEMORY`.
const AT_ONCE: usize = 4;
/// How many of those people without a confirmed account may have together, so that one place stays for the others.
const GUESTS_AT_ONCE: usize = 3;
/// How many of those one person may have, with all their tokens together.
const EACH_AT_ONCE: usize = 2;

pub struct Shapes {
    places: Places,
}

#[singleton]
async fn shapes() -> laravel::Result<Shapes> {
    Ok(Shapes {
        places: Places::new(AT_ONCE, GUESTS_AT_ONCE, EACH_AT_ONCE),
    })
}

/// The names of the layers whose shapes can be read. There are none in versions that were converted before.
pub fn layers(version: &DatasetVersion) -> laravel::Result<Vec<String>> {
    let Meta::Vector(meta) = Meta::of(version)? else {
        return Ok(Vec::new());
    };
    let count = meta.features.min(meta.tables);

    Ok(meta.layers.into_iter().take(count).map(|layer| layer.name).collect())
}

/// Where the shape of a row is among the shapes of a layer. Nothing for a row without a shape, or that there is not.
pub async fn position(
    files: &LargeFiles,
    version: &DatasetVersion,
    layer: usize,
    row: u64,
) -> laravel::Result<Option<u64>> {
    let key = version.features_rows_key(layer);
    // Eight bytes for each row, which this reads itself: they are numbers and nothing else.
    let rows = size_of(files, &key).await? / 8;
    if row == 0 || row > rows {
        return Ok(None);
    }
    let mut part = files.read(&key, (row - 1) * 8..row * 8).await?;
    let mut bytes = Vec::new();
    while let Some(piece) = part.next().await {
        bytes.extend_from_slice(&piece?);
    }

    Ok(position_of(&Entry(Bytes::from(bytes)), 1)?)
}

/// One entry of the list of rows, so that the crate that writes the list also reads it.
#[derive(Clone)]
struct Entry(Bytes);

impl geotrove_features::Source for Entry {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }

    fn read(&self, range: std::ops::Range<u64>) -> std::io::Result<Bytes> {
        Ok(self.0.slice(range.start as usize..range.end as usize))
    }
}

impl Shapes {
    /// Starts the answer about one layer. `end` gets `{"next": …, "returned": …}` and may add a last piece.
    pub async fn start(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        layer: usize,
        asked: Asked,
        person: &Person,
        end: impl FnOnce(Value) -> laravel::Result<Option<Bytes>> + Send + 'static,
    ) -> laravel::Result<Pieces> {
        let seconds = feature::value(settings::question_seconds).await?;
        let seconds: u64 = seconds.unwrap_or(settings::QUESTION_SECONDS).get().into();
        // A program such as QGIS asks for several pages at once, so they wait for a place.
        let places = self
            .places
            .take(Some(person), Duration::from_secs(seconds))
            .await?
            .ok_or_else(|| {
                laravel::abort_with(
                    429,
                    lang::get!("Geotrove is busy with other requests for shapes. Try again in a minute."),
                )
            })?;

        let table = version.table_key(layer);
        let features = version.features_key(layer);
        let sizes = (size_of(&files, &table).await?, size_of(&files, &features).await?);
        let task = serde_json::to_vec(&Task {
            seconds,
            table: sizes.0,
            features: sizes.1,
            asked,
        })?;
        let id = version.id;
        let asking = Asking::spawn(ANSWER_FEATURES, vec![(table, sizes.0), (features, sizes.1)], task)
            .await?
            .ok_or_else(|| broke_off(id))?;
        let (pieces, taken) = mpsc::channel(2);
        let export_seconds = feature::value(settings::export_seconds).await?;
        let export_seconds: u64 = export_seconds.unwrap_or(settings::EXPORT_SECONDS).get().into();

        // A task of its own, so that it ends on time also when the reader takes nothing.
        tokio::spawn(async move {
            let _places = places;
            let work = exports::write(files, id, asking, &pieces, end);
            let ended = tokio::select! {
                ended = timeout(Duration::from_secs(export_seconds), work) => ended,
                // Nobody waits for the answer any more.
                () = pieces.closed() => return,
            };
            match ended {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    laravel::report(laravel::Error::msg(format!("the shapes of version {id}: {error}")));
                    // Nobody may be there to tell.
                    let _ = pieces.send_timeout(Err(broke_off(id)), exports::IDLE).await;
                }
                // Dropping the channel says that the answer is not whole.
                Err(_) => {}
            }
        });

        Ok(taken)
    }
}

/// The first piece, within the time that an answer may take. Whatever cannot be read at all is known by then.
pub async fn first(pieces: &mut Pieces) -> laravel::Result<Option<Bytes>> {
    let seconds = feature::value(settings::question_seconds).await?;
    let seconds: u64 = seconds.unwrap_or(settings::QUESTION_SECONDS).get().into();
    match timeout(Duration::from_secs(seconds), pieces.recv()).await {
        Ok(Some(Ok(first))) => Ok(first),
        _ => Err(laravel::abort_with(
            422,
            lang::get!("These shapes could not be read. Ask for fewer at a time, or download the file."),
        )),
    }
}

fn broke_off(id: laravel::str::Uuid) -> laravel::Error {
    laravel::Error::msg(format!("the shapes of version {id} could not be read"))
}
