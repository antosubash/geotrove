//! Sends a file in parts. A note next to the login lets the same command continue after a break.

use std::collections::HashMap;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{Context, bail};
use futures_util::StreamExt;
use indicatif::{ProgressBar, ProgressStyle};
use reqwest::header::CONTENT_LENGTH;
use reqwest::{Body, Method};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::api::{self, Api, status_of};
use crate::commands::field;
use crate::config;
use crate::text::say;

/// A part may take as long as the server allows.
const PART: Duration = Duration::from_secs(60 * 60);
/// Joining the parts of a large file takes a while.
const COMPLETE: Duration = Duration::from_secs(15 * 60);

#[derive(clap::Args)]
pub struct Upload {
    file: PathBuf,
    /// Add a version to this dataset.
    #[arg(long, required_unless_present = "title", conflicts_with_all = ["title", "licence", "description"])]
    dataset: Option<String>,
    /// Create a dataset with this title.
    #[arg(long, requires = "licence")]
    title: Option<String>,
    #[arg(long)]
    licence: Option<String>,
    #[arg(long)]
    description: Option<String>,
    /// What has changed since the last version. Needed once the dataset has shown one.
    #[arg(long, requires = "dataset")]
    note: Option<String>,
    /// Wait until the conversion has ended.
    #[arg(long)]
    wait: bool,
}

/// What an unfinished upload was doing.
#[derive(Serialize, Deserialize)]
struct Note {
    size: u64,
    /// When the file was changed last. Another time means other bytes.
    changed: u128,
    dataset: String,
    version: Option<String>,
    #[serde(default)]
    part_size: u64,
    /// The file is complete on the server, and only the end of the conversion is waited for.
    #[serde(default)]
    sent: bool,
}

struct File {
    /// Where it really is, to know it again.
    path: PathBuf,
    name: String,
    size: u64,
    changed: u128,
}

impl File {
    fn at(path: &Path) -> anyhow::Result<Self> {
        // The name as given: a link may point to a file that is named after its content.
        let name = path.file_name().and_then(|name| name.to_str());
        let name = name.context("the file's name is not valid text")?.to_owned();
        let path = std::fs::canonicalize(path).with_context(|| format!("cannot open {}", path.display()))?;
        let meta = std::fs::metadata(&path)?;
        if !meta.is_file() {
            bail!("{name} is not a file");
        }
        if meta.len() == 0 {
            bail!("{name} is empty");
        }
        let changed = meta.modified()?.duration_since(UNIX_EPOCH)?.as_nanos();

        Ok(Self {
            path,
            name,
            size: meta.len(),
            changed,
        })
    }
}

pub async fn run(upload: Upload) -> anyhow::Result<()> {
    let api = Api::current()?;
    let file = File::at(&upload.file)?;
    let target = match &upload.dataset {
        Some(dataset) => format!("to\0{}", api::id(dataset)?),
        None => format!(
            "new\0{:?}\0{:?}\0{:?}",
            upload.title, upload.licence, upload.description
        ),
    };
    // The same file to the same place on the same server continues. Anything else is its own upload.
    let key = format!("{}\0{}\0{target}", api.server, file.path.display());
    let key = config::hashed(&key);
    let _lock = config::lock(&key)?;
    let note_path = config::upload_note(&key)?;

    let mut note: Option<Note> = config::read(&note_path)?;
    if let Some(old) = note
        .as_mut()
        .filter(|note| (note.size, note.changed) != (file.size, file.changed))
    {
        eprintln!("The file has changed since the last try, so it is sent from the start.");
        if let Some(version) = old.version.take().filter(|_| !old.sent) {
            // The server would end it after a while anyway.
            let _ = give_up(&api, &version).await;
        }
        old.sent = false;
        (old.size, old.changed) = (file.size, file.changed);
    }

    // An earlier run sent the whole file, and broke off while it waited for the conversion.
    if let Some(sent) = note.take_if(|note| note.sent) {
        let version = sent.version.unwrap_or_default();
        match api.get(&format!("versions/{}", api::id(&version)?)).await {
            Ok(_) => return finish(&api, &upload, &file, &note_path, &sent.dataset, &version).await,
            // Deleted since, so it is sent anew.
            Err(error) if status_of(&error) == Some(404) => config::remove(&note_path)?,
            Err(error) => return Err(error),
        }
    }

    let (mut announced_again, mut created_again) = (false, false);
    let (mut done, version) = loop {
        let mut current = match note.take() {
            Some(note) => note,
            None => Note {
                size: file.size,
                changed: file.changed,
                dataset: match &upload.dataset {
                    Some(dataset) => dataset.clone(),
                    None => create(&api, &upload).await?,
                },
                version: None,
                part_size: 0,
                sent: false,
            },
        };
        // Kept before the file is announced, so that a break never makes a second dataset.
        config::write(&note_path, &current)?;

        match send(&api, &file, upload.note.as_deref(), &mut current, &note_path).await {
            Ok(version) => break (current, version),
            // The server no longer knows this upload, or parts of it.
            Err(error)
                if !announced_again && current.version.is_some() && matches!(status_of(&error), Some(404 | 409)) =>
            {
                announced_again = true;
                eprintln!("The server has ended this upload, so it starts again.");
                current.version = None;
                note = Some(current);
            }
            // The dataset that an earlier try created is gone.
            Err(error) if !created_again && upload.dataset.is_none() && status_of(&error) == Some(404) => {
                created_again = true;
                config::remove(&note_path)?;
            }
            Err(error) => {
                return Err(error.context(format!("the file is not in dataset {}", current.dataset)));
            }
        }
    };
    done.sent = true;
    config::write(&note_path, &done)?;

    finish(&api, &upload, &file, &note_path, &done.dataset, &version).await
}

/// Says where the file is, and waits if asked. The note goes once nothing is left to do.
async fn finish(
    api: &Api,
    upload: &Upload,
    file: &File,
    note_path: &Path,
    dataset: &str,
    version: &str,
) -> anyhow::Result<()> {
    say!("Uploaded {} to dataset {dataset} as version {version}.", file.name);
    if upload.wait
        && let Some(failure) = converted(api, version).await?
    {
        config::remove(note_path)?;
        bail!("the conversion failed: {failure}");
    }

    config::remove(note_path)
}

async fn create(api: &Api, upload: &Upload) -> anyhow::Result<String> {
    let dataset = json!({
        "title": upload.title,
        "licence": upload.licence,
        "description": upload.description.as_deref().unwrap_or_default(),
    });
    let created = api.once(Method::POST, "datasets", &dataset).await?;
    let id = created["id"].as_str().context("the server gave no id")?;

    Ok(api::id(id)?.to_owned())
}

/// Brings the file into the version of the note, which it announces first if there is none.
async fn send(
    api: &Api,
    file: &File,
    change_note: Option<&str>,
    note: &mut Note,
    note_path: &Path,
) -> anyhow::Result<String> {
    let arrived = match &note.version {
        Some(version) => arrived(api, version).await?,
        None => {
            let announced = json!({ "name": file.name, "size": file.size, "change_note": change_note });
            let path = format!("datasets/{}/versions", api::id(&note.dataset)?);
            let answer = api.once(Method::POST, &path, &announced).await?;
            let version = answer["version_id"].as_str().context("the server gave no id")?;
            note.version = Some(api::id(version)?.to_owned());
            note.part_size = answer["part_size"]
                .as_u64()
                .filter(|&size| size > 0)
                .context("the server gave no part size")?;
            config::write(note_path, note)?;
            HashMap::new()
        }
    };
    let version = note.version.clone().context("the upload has no version")?;
    if note.part_size == 0 {
        bail!("the note of this upload is damaged: remove {}", note_path.display());
    }

    let bar = ProgressBar::new(file.size);
    bar.set_style(ProgressStyle::with_template(
        "{wide_bar} {bytes}/{total_bytes} {bytes_per_sec}",
    )?);
    let mut start = 0;
    let mut number = 1;
    while start < file.size {
        let size = note.part_size.min(file.size - start);
        bar.set_position(start);
        if arrived.get(&number) != Some(&size) {
            // Another request may have finished the upload, which `complete` then finds.
            match part(api, file, &version, number, start, size, &bar).await {
                Err(error) if status_of(&error) == Some(409) && finished(api, &version).await? => break,
                sent => sent?,
            }
        }
        start += size;
        number += 1;
    }
    bar.finish_and_clear();

    let now = File::at(&file.path)?;
    if (now.size, now.changed) != (file.size, file.changed) {
        bail!("the file changed while it was sent: run the command again");
    }
    let path = format!("versions/{version}/complete");
    api::retried(async || api::send(api.request(Method::POST, &path).timeout(COMPLETE)).await).await?;

    Ok(version)
}

/// The sizes of the parts that the server has, by number.
async fn arrived(api: &Api, version: &str) -> anyhow::Result<HashMap<u64, u64>> {
    let parts = api.get(&format!("versions/{}/parts", api::id(version)?)).await?;

    Ok(parts
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| Some((part["number"].as_u64()?, part["size"].as_u64()?)))
        .collect())
}

async fn part(
    api: &Api,
    file: &File,
    version: &str,
    number: u64,
    start: u64,
    size: u64,
    bar: &ProgressBar,
) -> anyhow::Result<()> {
    let path = format!("versions/{version}/parts/{number}");
    api::retried(async || {
        bar.set_position(start);
        // Read from the disk as it goes out, so a part is never in memory as a whole.
        let bytes = async {
            let mut open = tokio::fs::File::open(&file.path).await?;
            open.seek(SeekFrom::Start(start)).await?;
            Ok::<_, std::io::Error>(ReaderStream::with_capacity(open.take(size), 256 * 1024))
        }
        .await
        .map_err(|error| api::Failed::Broke(anyhow::Error::new(error).context("cannot read the file")))?;
        let counted = bar.clone();
        let body = Body::wrap_stream(bytes.inspect(move |chunk| {
            if let Ok(chunk) = chunk {
                counted.inc(chunk.len() as u64);
            }
        }));

        api::send(
            api.request(Method::PUT, &path)
                .header(CONTENT_LENGTH, size)
                .body(body)
                .timeout(PART),
        )
        .await
    })
    .await?;

    Ok(())
}

/// Whether the file is complete on the server, though not every part was sent by this run.
async fn finished(api: &Api, version: &str) -> anyhow::Result<bool> {
    match api.get(&format!("versions/{version}")).await?["status"].as_str() {
        Some("uploading") => Ok(false),
        _ => Ok(true),
    }
}

async fn give_up(api: &Api, version: &str) -> anyhow::Result<()> {
    let path = format!("versions/{}/upload", api::id(version)?);
    api::retried(async || api::send(api.request(Method::DELETE, &path)).await).await?;

    Ok(())
}

/// Waits until the conversion has ended. Answers with why it failed, if it did.
async fn converted(api: &Api, version: &str) -> anyhow::Result<Option<String>> {
    eprintln!("Waiting for the conversion.");
    let mut pause = 1;
    loop {
        let status: Value = api.get(&format!("versions/{version}")).await?;
        match status["status"].as_str() {
            Some("ready") => {
                say!("Ready.");
                mention_release(&status);
                return Ok(None);
            }
            Some("failed") => return Ok(Some(why_it_failed(&status))),
            _ => {}
        }
        pause = (pause * 2).min(10);
        tokio::time::sleep(Duration::from_secs(pause)).await;
    }
}

/// An assistant is not told the reason if it may not see the version.
fn why_it_failed(version: &Value) -> String {
    match version.get("failure_reason") {
        Some(_) => field(version, "failure_reason"),
        None => "the owner sees the reason on the page of the dataset".to_owned(),
    }
}

/// Says so when nobody else gets a version yet that is ready, or may not get it yet.
pub fn mention_release(version: &Value) {
    if let Some(line) = release_line(version) {
        say!("{line}");
    }
}

fn release_line(version: &Value) -> Option<String> {
    if version["status"] != "ready" {
        return None;
    }
    match version.get("released_at") {
        Some(Value::Null) => Some(format!(
            "Not released yet. Others get it after: geotrove release {}",
            field(version, "id")
        )),
        Some(_) => None,
        // An assistant that may not see the version is not told, and must not say that others have it.
        None => Some("It may wait for its release. The owner sees that on the page of the dataset.".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_the_server_keeps_back_is_not_passed_over() {
        let hidden = json!({ "id": "1", "status": "ready" });
        assert!(release_line(&hidden).is_some_and(|line| line.contains("may wait")));
        let waits = json!({ "id": "1", "status": "ready", "released_at": null });
        assert!(release_line(&waits).is_some_and(|line| line.contains("geotrove release 1")));
        let released = json!({ "id": "1", "status": "ready", "released_at": "2027-01-31T00:00:00Z" });
        assert_eq!(release_line(&released), None);
        assert_eq!(release_line(&json!({ "id": "1", "status": "converting" })), None);

        assert!(why_it_failed(&json!({ "status": "failed" })).contains("the owner sees"));
        let told = json!({ "status": "failed", "failure_reason": "It is damaged." });
        assert_eq!(why_it_failed(&told), "It is damaged.");
    }
}
