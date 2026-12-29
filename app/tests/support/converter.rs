//! A stand-in for the converter, which keeps to the contract in the build plan.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use app::jobs::ConvertVersion;
use app::models::DatasetVersion;
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tempfile::TempDir;

/// Answers in all attempts' folders until it is dropped.
pub struct Converter {
    pub scratch: TempDir,
    starts: Arc<AtomicUsize>,
    pub stop: Arc<AtomicBool>,
}

impl Converter {
    /// `convert` runs once a job may convert. If it returns false, the job goes on until it is cancelled.
    pub fn start(convert: impl Fn(&Path) -> bool + Send + 'static) -> Self {
        Self::run(None, convert)
    }

    /// As for an archive, of which `bytes` have to be unpacked before anything is known about the map.
    pub fn unpacking(bytes: u64, convert: impl Fn(&Path) -> bool + Send + 'static) -> Self {
        Self::run(Some(bytes), convert)
    }

    fn run(unpacked: Option<u64>, convert: impl Fn(&Path) -> bool + Send + 'static) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let (starts, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (folder, counter, stopped) = (scratch.path().to_owned(), starts.clone(), stop.clone());
        thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                for attempt in attempts(&folder) {
                    answer(&attempt, unpacked, &counter, &convert);
                }
                thread::sleep(Duration::from_millis(10));
            }
        });
        Self { scratch, starts, stop }
    }

    pub fn starts(&self) -> usize {
        self.starts.load(Ordering::Relaxed)
    }

    pub fn app(&self) -> Application {
        app::testing::configure()
            .with_env("SCRATCH_DIR", self.scratch.path().to_str().unwrap())
            .with_env("QUEUE_CONNECTION", "database")
            .create()
    }

    pub async fn assert_clean(&self) -> laravel::Result<()> {
        assert_eq!(fs::read_dir(self.scratch.path())?.count(), 0);
        let reserved = db::query!("SELECT count(*) FROM scratch_reservations")
            .scalar::<i64>()
            .await?;
        assert_eq!(reserved, Some(0));
        Ok(())
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn attempts(scratch: &Path) -> Vec<PathBuf> {
    let folders = |folder: &Path| -> Vec<PathBuf> {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).filter(|path| path.is_dir()).collect()
    };
    folders(scratch).iter().flat_map(|version| folders(version)).collect()
}

fn answer(folder: &Path, unpacked: Option<u64>, starts: &AtomicUsize, convert: &impl Fn(&Path) -> bool) {
    let has = |name: &str| folder.join(name).exists();
    // The worker may have removed the folder in the meantime.
    let write = |name: &str, content: &str| fs::write(folder.join(name), content).ok();
    if has("stopped") {
        return;
    }
    if has("cancel") {
        write("stopped", "");
    } else if has("job.json") && !has("work") {
        if fs::create_dir(folder.join("work")).is_err() {
            return;
        }
        starts.fetch_add(1, Ordering::Relaxed);
        match unpacked {
            Some(bytes) => write("unpack.json", &json!({ "bytes": bytes }).to_string()),
            None => write("size.json", r#"{"bytes":1000}"#),
        };
    } else if has("unpack-go") && !has("size.json") {
        write("size.json", r#"{"bytes":1000}"#);
    } else if has("work") && has("go") && convert(folder) {
        write("stopped", "");
    }
}

pub fn give(folder: &Path, result: &Value) -> bool {
    fs::write(folder.join("result.json"), result.to_string()).unwrap();
    true
}

pub async fn send(version: &DatasetVersion) -> laravel::Result<()> {
    let sent = ConvertVersion { version_id: version.id }.dispatch().await?;
    assert!(sent.is_some());
    Ok(())
}

/// Runs what is due now, as a worker does.
pub async fn work(app: &Application) {
    app.command("queue:work --queue=conversions --stop-when-empty")
        .await
        .assert_successful();
}

pub async fn fresh(version: &DatasetVersion) -> laravel::Result<DatasetVersion> {
    DatasetVersion::find_or_fail(version.id).await
}
