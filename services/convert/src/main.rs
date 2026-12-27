//! Turns uploaded files into map-ready ones, each job in a sandbox of its own.

mod formats;
mod grid;
mod images;
mod job;
mod notes;
mod raster;
mod reader;
mod sandbox;
mod table;
mod vector;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::{env, fs, io};

const LOOK_EVERY: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    // Started by a job, inside its sandbox.
    if let Some(args) = reader::command(&args) {
        return match reader::run(args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }

    let version = match sandbox::gdal_version() {
        Ok(version) => version,
        Err(error) => {
            eprintln!("The sandbox does not start: {error}");
            return ExitCode::FAILURE;
        }
    };

    if args.get(1).map(String::as_str) == Some("check") {
        println!("{version}");
        return ExitCode::SUCCESS;
    }

    let scratch = PathBuf::from(env::var_os("SCRATCH_DIR").unwrap_or_else(|| "/scratch".into()));
    let time_limit = match env::var("CONVERT_TIME_LIMIT_SECONDS").map(|text| text.parse()) {
        Ok(Ok(seconds)) => Duration::from_secs(seconds),
        Err(env::VarError::NotPresent) => job::TIME_LIMIT,
        _ => {
            eprintln!("CONVERT_TIME_LIMIT_SECONDS must be a whole number");
            return ExitCode::FAILURE;
        }
    };

    println!("Ready with {version}. Waiting for jobs.");
    let mut running = HashMap::new();
    loop {
        running.retain(|_, job: &mut JoinHandle<()>| !job.is_finished());
        if let Err(error) = look_for_jobs(&scratch, time_limit, &mut running) {
            eprintln!("Cannot look for jobs: {error}");
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// Goes through all `{version}/{attempt}` folders in scratch.
fn look_for_jobs(
    scratch: &Path,
    time_limit: Duration,
    running: &mut HashMap<PathBuf, JoinHandle<()>>,
) -> io::Result<()> {
    for version in folders_in(scratch)? {
        // The worker may delete a folder at any moment.
        for folder in folders_in(&version).unwrap_or_default() {
            if running.contains_key(&folder) {
                continue;
            }
            match look_at(&folder, time_limit) {
                Ok(Some(job)) => _ = running.insert(folder, job),
                Ok(None) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => job::log(&folder, error),
            }
        }
    }
    Ok(())
}

/// Decides from the files alone what to do with a folder whose job is not running, so that a
/// restarted converter comes to the same answer.
fn look_at(folder: &Path, time_limit: Duration) -> io::Result<Option<JoinHandle<()>>> {
    if folder.join("stopped").exists() {
        return Ok(None);
    }
    let work = folder.join("work");
    // `work` is there from the start of a job. So this one has ended, or a restart ended it.
    if folder.join("cancel").exists() || work.exists() {
        job::write(folder, "stopped", b"")?;
        return Ok(None);
    }
    if !folder.join("job.json").exists() {
        return Ok(None);
    }
    fs::create_dir(&work)?;
    let folder = folder.to_owned();
    thread::Builder::new()
        .spawn(move || job::run(&folder, time_limit))
        .map(Some)
}

fn folders_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            folders.push(entry.path());
        }
    }
    Ok(folders)
}
