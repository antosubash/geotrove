//! Brings a record of Zenodo into a new dataset: one file becomes the map, the others become attachments.

use std::pin::pin;
use std::sync::Arc;

use laravel::axum::body::{Body, Bytes};
use laravel::http::client;
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::{Stream, StreamExt, try_stream};
use laravel::time::Timestamp;
use laravel::{db, storage};
use md5::{Digest, Md5};
use tokio::sync::Mutex;

use crate::jobs::TellAboutFile;
use crate::models::{Attachment, Dataset, DatasetKind, DatasetVersion, Kind, Status, User, ZenodoImport};
use crate::services::fair_queue::{self, Work};
use crate::services::large_files::{self, LargeFiles, PART_SIZE};
use crate::services::zenodo::{File, Record, Trouble, Zenodo};
use crate::services::zenodo_bundle::{self, Shapefile};
use crate::services::{details, hex, storage_use, uploads};
use crate::validation::Lines;

/// How long a title, a licence and the name of an original may be.
const LONGEST_LINE: usize = 255;
const LONGEST_DESCRIPTION: usize = 10_000;

/// What can become of a file of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// The map, or an attachment of another map.
    Map(Kind, &'static str),
    /// Goes into the archive of a shapefile, or becomes an attachment of another map.
    Part,
    Attachment,
    /// Above the limit, so it stays on Zenodo.
    TooLarge,
}

impl Use {
    pub fn of(file: &File, max_bytes: u64) -> Self {
        if file.size.unsigned_abs() > max_bytes {
            return Self::TooLarge;
        }

        match uploads::kind_of(DatasetKind::Data, &file.name) {
            Some((kind, extension)) if file.size > 0 && file.name.chars().count() <= LONGEST_LINE => {
                Self::Map(kind, extension)
            }
            _ => Self::Attachment,
        }
    }
}

/// What can become of each file of a record.
pub fn uses(files: &[File], max_bytes: u64) -> Vec<(&File, Use)> {
    let shapefiles: Vec<_> = files
        .iter()
        .filter_map(|file| Shapefile::of(file, files))
        .filter(|shapefile| is_taken(shapefile, max_bytes))
        .collect();

    files
        .iter()
        .map(|file| {
            let becomes = if shapefiles.iter().any(|one| one.shp.name == file.name) {
                Use::Map(Kind::Vector, "zip")
            } else if shapefiles
                .iter()
                .any(|one| one.beside.iter().any(|part| part.name == file.name))
            {
                Use::Part
            } else {
                Use::of(file, max_bytes)
            };
            (file, becomes)
        })
        .collect()
}

/// Whether the files of a shapefile are not too large together, and its name is not too long.
fn is_taken(shapefile: &Shapefile, max_bytes: u64) -> bool {
    shapefile.size().unsigned_abs() <= max_bytes && shapefile.name().chars().count() <= LONGEST_LINE
}

/// What these files take up together.
pub fn size_of<'a>(files: impl IntoIterator<Item = &'a File>) -> u64 {
    files
        .into_iter()
        .fold(0, |sum, file| sum.saturating_add(file.size.unsigned_abs()))
}

/// Makes the private dataset and sends the job that fetches its files. `others` become attachments.
pub async fn start(
    owner: &User,
    record: &Record,
    map: &File,
    (kind, extension): (Kind, &str),
    others: &[&File],
    parts: Option<&[&File]>,
) -> laravel::Result<Dataset> {
    db::transaction(async |_| {
        let files = others.iter().copied().chain([map]);
        storage_use::make_room(owner.id, Some(owner), size_of(files), "file").await?;
        let dataset = create!(Dataset {
            owner_id: owner.id,
            title: shortened(&record.title, LONGEST_LINE),
            description: shortened(&record.description, LONGEST_DESCRIPTION),
            licence: shortened(record.licence.as_deref().unwrap_or("Not given on Zenodo"), LONGEST_LINE),
            keywords: keywords(&record.keywords),
            authors: authors(&record.authors),
            source_url: record.url(),
            source_doi: record.doi.clone(),
        })
        .await?;

        let id = laravel::str::uuid7();
        create!(DatasetVersion {
            id: id,
            dataset_id: dataset.id,
            number: 1,
            kind: kind,
            status: Status::Importing,
            original_key: format!("originals/{id}/source.{extension}"),
            original_name: &map.name,
            size_bytes: map.size,
        })
        .await?;
        create!(ZenodoImport {
            version_id: id,
            record_id: record.id,
            checksum: &map.checksum,
            parts: parts.map(serde_json::to_value).transpose()?,
        })
        .await?;
        for file in others {
            let attachment = laravel::str::uuid7();
            create!(Attachment {
                id: attachment,
                version_id: id,
                name: &file.name,
                size_bytes: file.size,
                checksum: &file.checksum,
                key: format!("attachments/{id}/{attachment}/file"),
            })
            .await?;
        }

        fair_queue::send_after_commit(Work::Import, id).await?;

        Ok(dataset)
    })
    .await
}

/// Fetches what is still missing and sends the original to be converted. Every step may be repeated.
pub async fn run(zenodo: &Zenodo, files: &LargeFiles, version_id: Uuid) -> laravel::Result<()> {
    let version = DatasetVersion::find(version_id).await?;
    let Some(version) = version.filter(|version| version.status == Status::Importing) else {
        return Ok(());
    };
    let import = ZenodoImport::find_or_fail(version_id).await?;

    let parts: Option<Vec<File>> = import.parts.map(serde_json::from_value).transpose()?;
    let mut wanted = Vec::new();
    // The original that is to be zipped from the parts, unless an earlier attempt has done that.
    let mut to_zip = None;
    if let Some(parts) = &parts {
        if files.size(&version.original_key).await?.is_none() {
            let waiting = |file: &File| (zenodo_bundle::part_key(version_id, &file.name), file.clone());
            wanted.extend(parts.iter().map(waiting));
            to_zip = Some(parts);
        }
    } else {
        let original = File {
            name: version.original_name.clone(),
            size: version.size_bytes,
            checksum: import.checksum.clone(),
        };
        wanted.push((version.original_key.clone(), original));
    }
    wanted.extend(attachments_of(version_id).await?.into_iter().map(|attachment| {
        let file = File {
            name: attachment.name,
            size: attachment.size_bytes,
            checksum: attachment.checksum,
        };
        (attachment.key, file)
    }));

    for (key, file) in &wanted {
        let fetch = Fetch {
            zenodo,
            files,
            version_id,
            record_id: import.record_id,
            key,
            file,
        };
        if !fetch.run().await? {
            // The import has ended without this worker. It may just have opened an upload. If it even stored a file,
            // `remove_leftovers` finds that.
            return files.abort_unfinished(key).await;
        }
    }

    if let Some(parts) = to_zip
        && !zenodo_bundle::zip(files, version_id, &version.original_key, parts).await?
    {
        return Ok(());
    }
    let mut zipped = None;
    if let Some(parts) = &parts {
        // Before the parts go, so that a retry can still make the original from them.
        let size = files.size(&version.original_key).await?;
        let size = size.ok_or_else(|| laravel::Error::msg("the zipped original is gone"))?;
        zipped = Some(i64::try_from(size)?);
        for part in parts {
            storage::disk("s3")?
                .delete(&zenodo_bundle::part_key(version_id, &part.name))
                .await?;
        }
    }

    db::transaction(async |_| {
        let Some(mut version) = importing(version_id).await? else {
            return Ok(());
        };
        let size_bytes = zipped.unwrap_or(version.size_bytes);
        update!(version {
            status: Status::Converting,
            size_bytes: size_bytes
        })
        .await?;
        ZenodoImport::query()
            .filter(ZenodoImport::version_id.eq(version_id))
            .delete()
            .await?;
        fair_queue::send_after_commit(Work::Convert, version_id).await?;

        Ok(())
    })
    .await
}

/// Ends an import for good and removes what has arrived.
pub async fn give_up(files: &LargeFiles, version_id: Uuid, reason: Option<String>) -> laravel::Result<()> {
    let ended = db::transaction(async |_| {
        let Some(mut version) = importing(version_id).await? else {
            return Ok(None);
        };
        // The row in `zenodo_imports` stays: it tells a failed import from a failed conversion.
        update!(version {
            status: Status::Failed,
            failure_reason: reason,
        })
        .await?;
        TellAboutFile { version_id }.dispatch().await?;

        Ok(Some(version))
    })
    .await?;

    // Only now, so that another worker on this import sees that it has ended and stores nothing more.
    match ended {
        Some(version) => remove_files(files, &version).await,
        None => Ok(()),
    }
}

/// Removes the files of failed imports once more. A worker that had lost its job may have stored one while they were
/// being removed, or the storage may not have answered. Returns for how many imports.
pub async fn remove_leftovers(files: &LargeFiles) -> laravel::Result<usize> {
    let before: Timestamp = laravel::now().minus(1.hours()).into();
    let imports = ZenodoImport::query()
        .filter(ZenodoImport::files_removed_at.is_null())
        .get()
        .await?;

    let mut removed = 0;
    for mut import in imports {
        // Without a version, its dataset was deleted a moment ago, and the files go with it.
        let Some(version) = DatasetVersion::find(import.version_id).await? else {
            continue;
        };
        if version.status != Status::Failed || version.updated_at > before {
            continue;
        }
        // Trouble with one must not keep the others.
        match remove_files(files, &version).await {
            Ok(()) => {
                Attachment::query()
                    .filter(Attachment::version_id.eq(version.id))
                    .delete()
                    .await?;
                update!(import {
                    files_removed_at: laravel::now()
                })
                .await?;
                removed += 1;
            }
            Err(error) => laravel::report(error),
        }
    }

    Ok(removed)
}

async fn remove_files(files: &LargeFiles, version: &DatasetVersion) -> laravel::Result<()> {
    let attachments = attachments_of(version.id).await?;
    let keys = attachments.iter().map(|attachment| &attachment.key);
    for key in keys {
        files.abort_unfinished(key).await?;
        storage::disk("s3")?.delete(key).await?;
    }
    // The original, and the parts it may have been zipped from.
    files.remove_folder(&format!("originals/{}", version.id)).await?;

    Ok(())
}

/// Sends a new job for each import that waits for one in vain. Returns how many.
pub async fn send_again() -> laravel::Result<usize> {
    fair_queue::send_lost(Work::Import).await
}

pub async fn attachments_of(version_id: Uuid) -> laravel::Result<Vec<Attachment>> {
    Attachment::query()
        .filter(Attachment::version_id.eq(version_id))
        .order_by(Attachment::name.asc())
        .get()
        .await
}

/// Gives a version that is made from the file of another one the files that came with it. Both name the same stored
/// file, which is counted once and goes when the dataset does.
pub async fn keep_attachments(from: Uuid, to: Uuid) -> laravel::Result<()> {
    for attachment in attachments_of(from).await? {
        create!(Attachment {
            id: laravel::str::uuid7(),
            version_id: to,
            name: attachment.name,
            size_bytes: attachment.size_bytes,
            checksum: attachment.checksum,
            key: attachment.key,
        })
        .await?;
    }

    Ok(())
}

pub(crate) async fn is_importing(id: Uuid) -> laravel::Result<bool> {
    DatasetVersion::query()
        .filter(DatasetVersion::id.eq(id) & DatasetVersion::status.eq(Status::Importing))
        .exists()
        .await
}

/// The version with its row locked, unless its import has ended.
async fn importing(id: Uuid) -> laravel::Result<Option<DatasetVersion>> {
    Ok(uploads::locked(id)
        .await?
        .filter(|version| version.status == Status::Importing))
}

/// One file on its way from Zenodo to the storage.
struct Fetch<'a> {
    zenodo: &'a Zenodo,
    files: &'a LargeFiles,
    version_id: Uuid,
    record_id: i64,
    key: &'a str,
    file: &'a File,
}

impl Fetch<'_> {
    /// Returns false if the import has ended in the meantime.
    async fn run(&self) -> laravel::Result<bool> {
        while self.files.size(self.key).await? != Some(self.size()) {
            if !self.fetch_parts().await? {
                return Ok(false);
            }
        }
        // A second upload may be open if the answer to starting the first one was lost.
        self.files.abort_unfinished(self.key).await?;

        // Read from the storage, because parts may have arrived in an earlier attempt.
        if self.stored_checksum().await? != self.file.checksum {
            let name = &self.file.name;
            return Err(Trouble::Refused(format!(
                "{name} arrived damaged: its checksum is not the one on Zenodo."
            ))
            .into());
        }

        Ok(true)
    }

    /// Fetches the missing parts over one connection. If it breaks off after at least one part, `run` opens the next.
    async fn fetch_parts(&self) -> laravel::Result<bool> {
        let (upload_id, stored) = self.upload().await?;
        let count = large_files::part_count(self.size());
        if stored == count {
            // Only the last step was lost. There are no bytes left to ask for.
            return self.join(&upload_id).await;
        }

        let offset = stored * PART_SIZE;
        let incoming = self.zenodo.file(self.record_id, &self.file.name, offset).await?;
        let incoming = Arc::new(Mutex::new(Incoming {
            chunks: Box::new(incoming),
            rest: Bytes::new(),
        }));

        for number in stored + 1..=count {
            if !self.is_wanted().await? {
                return Ok(false);
            }
            let size = large_files::part_size(self.size(), number);
            let body = Body::from_stream(part(incoming.clone(), size));
            let sent = self
                .files
                .store_part(self.key, &upload_id, i32::try_from(number)?, size, body)
                .await;
            match sent {
                Ok(true) => {}
                // Another worker has joined the parts, or given up. `run` finds out.
                Ok(false) => return self.is_wanted().await,
                Err(error) if laravel::Error::status(&error) != 400 => return Err(error),
                Err(_) if number > stored + 1 => return Ok(true),
                Err(_) => {
                    return Err(Trouble::Passing(lang::get!("The download from Zenodo keeps breaking off.")).into());
                }
            }
        }
        // An error after the last byte does no harm: size and checksum are still to be checked.
        if let Some(Ok(_)) = incoming.lock().await.next(1).await {
            let name = &self.file.name;
            return Err(Trouble::Refused(format!("{name} is larger than Zenodo says.")).into());
        }

        self.join(&upload_id).await
    }

    async fn join(&self, upload_id: &str) -> laravel::Result<bool> {
        // Without parts, another worker has joined them.
        let parts = self.files.parts(self.key, upload_id).await?.unwrap_or_default();
        if !parts.is_empty() {
            self.files.complete(self.key, upload_id, &parts).await?;
        }

        Ok(true)
    }

    /// The upload that an earlier attempt left, or a new one, and how many parts it has from the start on.
    async fn upload(&self) -> laravel::Result<(String, u64)> {
        for id in self.files.unfinished(self.key).await? {
            if let Some(parts) = self.files.parts(self.key, &id).await? {
                let whole = (1..)
                    .zip(&parts)
                    .take_while(|(number, part)| {
                        u64::try_from(part.number) == Ok(*number)
                            && *number <= large_files::part_count(self.size())
                            && part.size == large_files::part_size(self.size(), *number)
                    })
                    .count();
                return Ok((id, whole as u64));
            }
        }

        Ok((self.files.start(self.key).await?, 0))
    }

    async fn is_wanted(&self) -> laravel::Result<bool> {
        is_importing(self.version_id).await
    }

    async fn stored_checksum(&self) -> laravel::Result<String> {
        let mut stored = pin!(self.files.read_whole(self.key, self.size()));
        let mut hash = Md5::new();
        while let Some(chunk) = stored.next().await {
            hash.update(&chunk?);
        }

        Ok(hex(hash.finalize()))
    }

    fn size(&self) -> u64 {
        // Never negative: a record with such a file is refused.
        self.file.size.unsigned_abs()
    }
}

/// A download that is cut into the parts of an upload.
struct Incoming {
    chunks: Box<dyn Stream<Item = Result<Bytes, client::Error>> + Send + Unpin>,
    /// What arrived together with the end of the last part.
    rest: Bytes,
}

impl Incoming {
    /// The next bytes, at most `most` of them.
    async fn next(&mut self, most: u64) -> Option<Result<Bytes, client::Error>> {
        while self.rest.is_empty() {
            match self.chunks.next().await? {
                Ok(chunk) => self.rest = chunk,
                Err(error) => return Some(Err(error)),
            }
        }
        let length = usize::try_from(most).unwrap_or(usize::MAX).min(self.rest.len());

        Some(Ok(self.rest.split_to(length)))
    }
}

/// The next `size` bytes, or fewer if the download ends early.
fn part(incoming: Arc<Mutex<Incoming>>, size: u64) -> impl Stream<Item = Result<Bytes, client::Error>> + Send {
    try_stream! {
        let mut incoming = incoming.lock().await;
        let mut missing = size;
        while missing > 0 {
            let Some(chunk) = incoming.next(missing).await else {
                break;
            };
            let chunk = chunk?;
            missing -= chunk.len() as u64;
            yield chunk;
        }
    }
}

fn shortened(text: &str, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text.to_owned();
    }

    text.chars().take(longest - 1).chain(['…']).collect()
}

/// As many as the edit page takes.
fn keywords(words: &[String]) -> String {
    let (most, longest) = (Lines::keywords().count, Lines::keywords().length);
    let words = words.join("\n");
    details::keywords(&words)
        .into_iter()
        .filter(|word| word.chars().count() <= longest)
        .take(most)
        .collect::<Vec<_>>()
        .join("\n")
}

/// As many as the edit page takes. If there are more, the last line says so.
fn authors(names: &[String]) -> String {
    let (most, longest) = (Lines::authors().count, Lines::authors().length);
    let mut lines: Vec<_> = names.iter().map(|name| shortened(name, longest)).collect();
    if lines.len() > most {
        let left_out = lines.len() - (most - 1);
        lines.truncate(most - 1);
        lines.push(format!("and {left_out} others"));
    }

    lines.join("\n")
}
