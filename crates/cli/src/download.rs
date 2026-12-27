//! Fetches the original into a file that ends in `.part`, and asks for the rest after a break.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use indicatif::{ProgressBar, ProgressStyle};
use reqwest::header::{CONTENT_RANGE, IF_RANGE, RANGE};
use reqwest::{Method, StatusCode};
use tokio::io::AsyncWriteExt;

use crate::api::{self, Api, Failed, Tries};
use crate::commands::field;
use crate::config;
use crate::text;

/// The longest silence before the connection counts as broken.
const SILENCE: Duration = Duration::from_secs(120);

pub async fn run(dataset: &str, to: Option<PathBuf>, force: bool) -> anyhow::Result<()> {
    let api = Api::current()?;
    let shown = api.get(&format!("datasets/{}", api::id(dataset)?)).await?;
    let version = &shown["version"];
    if version.is_null() {
        if !shown["withdrawn"].is_null() {
            bail!(
                "the owner withdrew this version: {}",
                field(&shown["withdrawn"], "reason")
            );
        }
        bail!("this dataset has no ready version");
    }
    let id = api::id(version["id"].as_str().context("the server gave no id")?)?;
    let size = version["size_bytes"].as_u64().context("the server gave no size")?;
    let name = version["name"]
        .as_str()
        .and_then(text::file_name)
        .unwrap_or_else(|| format!("{id}.bin"));
    let destination = match to {
        Some(to) if to.is_dir() => to.join(name),
        Some(to) => to,
        None => PathBuf::from(name),
    };
    let keep = || match !force && destination.symlink_metadata().is_ok() {
        true => Err(anyhow!(
            "{} already exists: use --force to replace it",
            destination.display()
        )),
        false => Ok(()),
    };
    keep()?;

    let partial = partial_of(&destination, id)?;
    // Two runs would write over each other. Held until the file has its name.
    let full = std::path::absolute(&partial)?;
    let _lock = config::lock(&full.to_string_lossy())?;
    fetch(&api, id, size, &partial).await?;

    keep()?;
    tokio::fs::rename(&partial, &destination)
        .await
        .with_context(|| format!("cannot write {}", destination.display()))?;
    println!("Downloaded {}.", destination.display());

    Ok(())
}

/// The file to collect into. The version is in the name, so the rest of another version is never
/// added to it. A long name is cut, so that the longer one still fits the file system.
fn partial_of(destination: &Path, id: &str) -> anyhow::Result<PathBuf> {
    let name = destination.file_name().context("give the name of a file")?;
    let name = name.to_string_lossy();

    Ok(destination.with_file_name(format!("{}.{id}.part", text::shortened(&name, 180))))
}

async fn fetch(api: &Api, id: &str, size: u64, partial: &Path) -> anyhow::Result<()> {
    let bar = ProgressBar::new(size);
    bar.set_style(ProgressStyle::with_template(
        "{wide_bar} {bytes}/{total_bytes} {bytes_per_sec}",
    )?);
    let mut tries = Tries::new();
    loop {
        let have = match tokio::fs::metadata(partial).await {
            Ok(meta) => meta.len(),
            Err(error) if error.kind() == ErrorKind::NotFound => 0,
            Err(error) => return Err(error.into()),
        };
        if have == size {
            bar.finish_and_clear();
            return Ok(());
        }
        // More than the whole file is not a part of it.
        let have = if have > size { 0 } else { have };
        bar.set_position(have);

        let outcome = piece(api, id, have, size, partial, &bar).await?;
        if tokio::fs::metadata(partial).await.map_or(0, |meta| meta.len()) > have {
            tries.progressed();
        }
        match outcome {
            Ok(()) => {
                if tokio::fs::metadata(partial).await.map_or(0, |meta| meta.len()) <= have {
                    let nothing = anyhow!("the server sends nothing more of the file");
                    tries.failed(Failed::Broke(nothing)).await?;
                }
            }
            Err(failed) => tries.failed(failed).await?,
        }
    }
}

/// One request for what is missing from `have` on. A break on the way is the inner error. The outer
/// one is a file that cannot be written, which another try would not change.
async fn piece(
    api: &Api,
    id: &str,
    have: u64,
    size: u64,
    partial: &Path,
    bar: &ProgressBar,
) -> anyhow::Result<Result<(), Failed>> {
    let local = || format!("cannot write {}", partial.display());
    // Before the request, so that a folder that is not there fails at once.
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(partial)
        .await
        .with_context(local)?;
    let mut request = api.endless(Method::GET, &format!("versions/{id}/download"));
    if have > 0 {
        request = request
            .header(RANGE, format!("bytes={have}-"))
            // Only the rest of the very same file. Otherwise the server sends all of it.
            .header(IF_RANGE, format!("\"{id}\""));
    }
    let sent = tokio::time::timeout(SILENCE, api::send(request))
        .await
        .unwrap_or_else(|_| Err(Failed::Broke(anyhow!("the server does not answer"))));
    let mut response = match sent {
        Ok(response) => response,
        Err(failed) => return Ok(Err(failed)),
    };

    let from = if response.status() == StatusCode::PARTIAL_CONTENT {
        let starts = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|range| range.to_str().ok())
            .is_some_and(|range| range.starts_with(&format!("bytes {have}-")));
        if !starts {
            let other = anyhow!("the server sent another piece than was asked for");
            return Ok(Err(Failed::Broke(other)));
        }
        have
    } else {
        0
    };

    file.set_len(from).await.with_context(local)?;
    tokio::io::AsyncSeekExt::seek(&mut file, std::io::SeekFrom::Start(from))
        .await
        .with_context(local)?;
    let mut position = from;
    let ended = loop {
        match tokio::time::timeout(SILENCE, response.chunk()).await {
            Ok(Ok(Some(chunk))) => {
                position += chunk.len() as u64;
                if position > size {
                    break Err(anyhow!("the server sent more than the file holds"));
                }
                file.write_all(&chunk).await.with_context(local)?;
                bar.set_position(position);
            }
            Ok(Ok(None)) => break Ok(()),
            Ok(Err(error)) => break Err(anyhow::Error::new(error).context("the download broke off")),
            Err(_) => break Err(anyhow!("the server went silent")),
        }
    };
    // What has arrived stays for the next try.
    file.flush().await.with_context(local)?;

    Ok(ended.map_err(Failed::Broke))
}
