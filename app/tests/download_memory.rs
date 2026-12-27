//! Alone in its file, because it measures the memory of the whole process.
#![cfg(target_os = "linux")]

mod support;

use laravel::stream::StreamExt;
use laravel::testing::prelude::*;
use support::{dataset_of, delete_original, open, user, version_with};

const MIB: u64 = 1024 * 1024;

/// The most memory this process has held at once, in bytes.
fn peak_memory() -> laravel::Result<u64> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let kilobytes: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.trim().strip_suffix("kB"))
        .ok_or_else(|| laravel::Error::msg("no VmHWM in /proc/self/status"))?
        .trim()
        .parse()?;

    Ok(kilobytes * 1024)
}

#[laravel::test]
async fn a_download_does_not_hold_the_file_in_memory(app: Application) -> laravel::Result<()> {
    let size = 512 * MIB;
    let file = tempfile::NamedTempFile::new()?;
    file.as_file().set_len(size)?;
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = version_with(&app, &dataset, "a.tif", file.path()).await?;

    let response = open(&app, &owner, &format!("/versions/{}/download", version.id)).await;
    let mut body = response.into_body().into_data_stream();
    let mut read = 0;
    while let Some(chunk) = body.next().await {
        read += chunk?.len() as u64;
    }

    delete_original(&version).await?;

    assert_eq!(read, size);
    let peak = peak_memory()? / MIB;
    assert!(peak < 200, "{peak} MiB");

    Ok(())
}
