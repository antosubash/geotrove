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

    // The version is in the name, so the rest of another version is never added to it.
    let mut partial = destination.clone().into_os_string();
    partial.push(format!(".{id}.part"));
    let partial = PathBuf::from(partial);
    fetch(&api, id, size, &partial).await?;

    keep()?;
    tokio::fs::rename(&partial, &destination)
        .await
        .with_context(|| format!("cannot write {}", destination.display()))?;
    println!("Downloaded {}.", destination.display());

    Ok(())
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

        match piece(api, id, have, size, partial, &bar).await {
            Ok(()) => {}
            Err(failed) => tries.failed(failed).await?,
        }
        let now = tokio::fs::metadata(partial).await.map_or(0, |meta| meta.len());
        if now > have {
            tries.progressed();
        } else if now < size {
            tries
                .failed(Failed::Broke(anyhow!("the server sends nothing more of the file")))
                .await?;
        }
    }
}

/// One request for what is missing from `have` on.
async fn piece(api: &Api, id: &str, have: u64, size: u64, partial: &Path, bar: &ProgressBar) -> Result<(), Failed> {
    let local = |error: std::io::Error| {
        Failed::Broke(anyhow::Error::new(error).context(format!("cannot write {}", partial.display())))
    };
    let mut request = api.request(Method::GET, &format!("versions/{id}/download"));
    if have > 0 {
        request = request
            .header(RANGE, format!("bytes={have}-"))
            // Only the rest of the very same file. Otherwise the server sends all of it.
            .header(IF_RANGE, format!("\"{id}\""));
    }
    let mut response = tokio::time::timeout(SILENCE, api::send(request))
        .await
        .map_err(|_| Failed::Broke(anyhow!("the server does not answer")))??;

    let from = if response.status() == StatusCode::PARTIAL_CONTENT {
        let starts = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|range| range.to_str().ok())
            .is_some_and(|range| range.starts_with(&format!("bytes {have}-")));
        if !starts {
            return Err(Failed::Broke(anyhow!(
                "the server sent another piece than was asked for"
            )));
        }
        have
    } else {
        0
    };

    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(partial)
        .await
        .map_err(local)?;
    file.set_len(from).await.map_err(local)?;
    tokio::io::AsyncSeekExt::seek(&mut file, std::io::SeekFrom::Start(from))
        .await
        .map_err(local)?;
    let mut position = from;
    let ended = loop {
        match tokio::time::timeout(SILENCE, response.chunk()).await {
            Ok(Ok(Some(chunk))) => {
                position += chunk.len() as u64;
                if position > size {
                    break Err(anyhow!("the server sent more than the file holds"));
                }
                file.write_all(&chunk).await.map_err(local)?;
                bar.set_position(position);
            }
            Ok(Ok(None)) => break Ok(()),
            Ok(Err(error)) => break Err(anyhow::Error::new(error).context("the download broke off")),
            Err(_) => break Err(anyhow!("the server went silent")),
        }
    };
    // What has arrived stays for the next try.
    file.flush().await.map_err(local)?;

    ended.map_err(Failed::Broke)
}
