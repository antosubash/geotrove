//! One conversion, from `job.json` to `result.json`. The build plan describes the files.

use std::cell::Cell;
use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::formats::Format;
use crate::reader::{self, archive::Member};
use crate::sandbox::{Ended, Finished, Sandbox};
use crate::spreadsheet;
use crate::{cover, features, formats, images, netcdf, plain, raster, table, vector};

/// One hour less than the worker waits, so that the owner gets a reason.
const TIME_LIMIT: Duration = Duration::from_hours(22);

/// Files that do not grow with the source, such as headers and descriptions.
const SMALL_FILES: u64 = 64 * 1024 * 1024;

/// The folder for the file of an archive.
const UNPACKED: &str = "unpacked";

#[derive(Deserialize)]
struct Order {
    kind: Kind,
    /// Left out for a GeoTIFF or a GeoPackage.
    format: Option<Format>,
    /// The columns of longitude and latitude that the owner chose, of a CSV or Parquet file.
    coordinates: Option<[String; 2]>,
    /// The app takes a table without places for a CSV or Parquet file that makes no points.
    #[serde(default)]
    or_table: bool,
    /// Only for `cover`.
    #[serde(default)]
    photos: Vec<cover::Order>,
    /// How many seconds the job may take. Left out for the usual limit.
    time_limit: Option<u32>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Raster,
    Vector,
    /// An archive of photos, which becomes many files.
    Images,
    /// Clean copies of photos, in which something is covered.
    Cover,
}

/// Why a job ends without a map.
pub enum Failure {
    /// The file is to blame. The owner reads this reason, and nobody tries again.
    Refused(String),
    /// It takes more disk space than was set aside.
    TooLarge,
    /// A table of which no two columns made points. Its owner can choose others.
    Unplaced { reason: String, columns: Vec<String> },
    /// The worker no longer wants the result.
    Cancelled,
    /// The server is to blame. There is no result, so the worker tries again.
    Broken(io::Error),
}

impl Failure {
    pub fn refused(reason: impl Into<String>) -> Self {
        Self::Refused(reason.into())
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Broken(error)
    }
}

/// Writes the line in one piece, because jobs run side by side.
pub fn log(folder: &Path, message: impl Display) {
    let line = format!("{}: {message}\n", folder.display());
    // A log that cannot be written is no reason to stop.
    _ = io::stdout().write_all(line.as_bytes());
}

pub fn run(folder: &Path) {
    let refused = |reason: &str| {
        log(folder, reason);
        json!({"ok": false, "reason": reason})
    };
    log(folder, "started");
    let result = match convert(folder) {
        Ok(meta) => json!({"ok": true, "meta": meta}),
        Err(Failure::Refused(reason)) => refused(&reason),
        Err(Failure::Unplaced { reason, columns }) => {
            let mut result = refused(&reason);
            result["columns"] = json!(columns);
            result
        }
        Err(Failure::TooLarge) => refused("This file needs far more disk space than its size suggests"),
        Err(Failure::Cancelled) => return log(folder, "cancelled"),
        Err(Failure::Broken(error)) => return log(folder, format!("gave up, {error}")),
    };
    match write_json(folder, "result.json", &result) {
        Ok(()) => log(folder, "finished"),
        Err(error) => log(folder, format!("cannot write the result, {error}")),
    }
}

fn convert(folder: &Path) -> Result<Value, Failure> {
    let order: Order = serde_json::from_slice(&fs::read(folder.join("job.json"))?).map_err(io::Error::from)?;
    let time_limit = order
        .time_limit
        .map_or(TIME_LIMIT, |seconds| Duration::from_secs(seconds.into()));
    let tools = Tools {
        folder: folder.to_owned(),
        deadline: Cell::new(Instant::now() + time_limit),
        space: Cell::new(SMALL_FILES),
        unpacked: Cell::new(None),
        chosen: order.coordinates.clone(),
    };
    fs::create_dir(tools.work().join("tmp"))?;

    let (mut kind, mut format) = (order.kind, order.format);
    // A zip may hold something else than shapefiles. Then its file is converted as if it had been
    // uploaded by itself.
    let mut from_archive = false;
    if matches!(kind, Kind::Vector) && format == Some(Format::Shapefile) {
        let source = format!("/source/{}", Format::Shapefile.source());
        let found: Option<Member> = tools.read(Format::Shapefile, &[reader::FIND_MAP, &source])?;
        if let Some(member) = found {
            tools.unpack(&source, member.bytes)?;
            kind = match member.format {
                Format::Geotiff | Format::Netcdf => Kind::Raster,
                _ => Kind::Vector,
            };
            format = Some(member.format);
            from_archive = true;
        }
    }

    let mut tables = 0;
    let (mut meta, outputs) = match kind {
        Kind::Raster if format == Some(Format::Netcdf) => {
            let plan = netcdf::plan(&tools)?;
            tools.wait_for_space(plan.bytes)?;
            let outputs = plan.outputs();
            (to_value(netcdf::convert(&tools, plan)?)?, outputs)
        }
        Kind::Raster => {
            let plan = raster::plan(&tools)?;
            tools.wait_for_space(plan.bytes)?;
            (
                to_value(raster::convert(&tools, &plan)?)?,
                vec![raster::OUTPUT.to_owned()],
            )
        }
        Kind::Vector => {
            let format = format.unwrap_or(Format::Gpkg);
            if matches!(format, Format::Xlsx | Format::Ods) {
                tools.wait_for_space(spreadsheet::plan(&tools, format)?)?;
                return spreadsheet::convert(&tools, format);
            }
            // Columns that the owner chose are meant to make points, or to say why not.
            if order.or_table
                && order.coordinates.is_none()
                && matches!(format, Format::Csv | Format::Parquet)
                && let Some(plan) = plain::plan(&tools, format)?
            {
                tools.wait_for_space(plan.bytes)?;
                return plain::convert(&tools, &plan).map_err(|failure| formats::with_columns(&tools, format, failure));
            }
            let made = (|| {
                let plan = vector::plan(&tools, format)?;
                tools.wait_for_space(plan.bytes)?;
                let meta = vector::convert(&tools, &plan)?;
                vector::write_tables(&tools, &plan, &meta)?;
                Ok(meta)
            })();
            let meta = made.map_err(|failure| formats::with_columns(&tools, format, failure))?;
            tables = meta.layers();
            (to_value(meta)?, vec![vector::OUTPUT.to_owned()])
        }
        Kind::Images => {
            tools.wait_for_space(images::plan(&tools)?)?;
            return Ok(to_value(images::convert(&tools)?)?);
        }
        Kind::Cover => {
            tools.wait_for_space(cover::plan(&tools, &order.photos)?)?;
            return Ok(to_value(cover::convert(&tools, &order.photos)?)?);
        }
    };
    let layers =
        (0..tables).flat_map(|number| [table::name(number), features::name(number), features::rows_name(number)]);
    for output in layers.chain(outputs) {
        if !tools.has_output(&output)? {
            return Err(io::Error::other("the output is not a plain file").into());
        }
    }
    if from_archive {
        meta["kind"] = to_value(kind)?;
    }
    Ok(meta)
}

fn to_value(meta: impl Serialize) -> io::Result<Value> {
    serde_json::to_value(meta).map_err(io::Error::from)
}

/// Runs programs on the files of one job.
pub struct Tools {
    folder: PathBuf,
    deadline: Cell<Instant>,
    /// How many bytes `work/` may hold.
    space: Cell<u64>,
    /// How many bytes were unpacked from an archive. Then the job reads them instead of `source/`.
    unpacked: Cell<Option<u64>>,
    chosen: Option<[String; 2]>,
}

impl Tools {
    pub fn chosen(&self) -> Option<&[String; 2]> {
        self.chosen.as_ref()
    }

    pub fn source(&self) -> PathBuf {
        match self.unpacked.get() {
            None => self.folder.join("source"),
            Some(_) => self.folder.join(UNPACKED),
        }
    }

    /// Unpacks the file of an archive, once the worker has set room for it aside.
    fn unpack(&self, source: &str, bytes: u64) -> Result<(), Failure> {
        self.wait_for("unpack.json", "unpack-go", bytes)?;
        self.space.set(bytes.saturating_add(SMALL_FILES));
        let _: () = self.read(Format::Shapefile, &[reader::UNPACK_MAP, source, UNPACKED])?;
        // Out of `work/`, where a program that reads it cannot change it.
        let made = self.work().join(UNPACKED);
        if !fs::symlink_metadata(&made)?.is_dir() {
            return Err(io::Error::other("nothing was unpacked").into());
        }
        fs::rename(made, self.folder.join(UNPACKED))?;
        self.unpacked.set(Some(bytes));
        self.space.set(SMALL_FILES);
        Ok(())
    }

    pub fn work(&self) -> PathBuf {
        self.folder.join("work")
    }

    /// Whether a file is there. What the sandbox left behind may be anything, also a link to another file.
    pub fn has_output(&self, name: &str) -> io::Result<bool> {
        Ok(fs::symlink_metadata(self.work().join(name))?.is_file())
    }

    /// Gives a part of the work less time than the whole job has left.
    pub fn within<T>(&self, limit: Duration, part: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
        let whole = self.deadline.get();
        self.deadline.set(whole.min(Instant::now() + limit));
        let result = part();
        self.deadline.set(whole);
        result
    }

    pub fn is_out_of_time(&self) -> bool {
        Instant::now() >= self.deadline.get()
    }

    /// Runs a program that does not need GDAL, as [`Self::gdal`] does.
    pub fn run(&self, program: &str, args: &[&str]) -> Result<Finished, Failure> {
        self.gdal(&[], program, args)
    }

    /// Runs a program of GDAL in the sandbox, where the folders of the job are `/source` and `/work`.
    /// It has only the named drivers.
    /// It may end with any exit code; what remains is an answer about the file.
    pub fn gdal(&self, drivers: &[&str], program: &str, args: &[&str]) -> Result<Finished, Failure> {
        let work = self.work();
        let sandbox = Sandbox {
            source: &self.source(),
            work: &work,
            largest_file: self.space.get().saturating_sub(space_used(&work)?),
            drivers,
        };
        let measured = Cell::new(Instant::now());
        let is_full = Cell::new(false);
        let must_stop = || {
            if measured.get().elapsed() > Duration::from_secs(1) {
                // A folder that cannot be measured may hold anything.
                is_full.set(space_used(&work).map_or(true, |bytes| bytes > self.space.get()));
                measured.set(Instant::now());
            }
            is_full.get() || self.is_cancelled() || self.is_out_of_time()
        };
        let finished = match sandbox.run(program, args, must_stop)? {
            Ended::ByItself(finished) => finished,
            Ended::Stopped if self.is_cancelled() => return Err(Failure::Cancelled),
            Ended::Stopped if is_full.get() => return Err(Failure::TooLarge),
            Ended::Stopped => return Err(Failure::refused("This file takes too long to convert")),
        };
        // GDAL may report success although it could not write everything.
        let is_out_of_space = ["No space left on device", "database or disk is full", "disk I/O error"]
            .iter()
            .any(|message| finished.errors.contains(message));
        if finished.code == 0 && !is_out_of_space {
            return Ok(finished);
        }

        let message: String = finished.errors.chars().take(2000).collect();
        let code = finished.code;
        log(&self.folder, format!("{program} ended with {code}: {}", message.trim()));
        if is_out_of_space {
            return Err(io::Error::from(io::ErrorKind::StorageFull).into());
        }
        const KILLED: i32 = 128 + 9;
        const FILE_TOO_LARGE: i32 = 128 + 25;
        match code {
            FILE_TOO_LARGE => Err(Failure::TooLarge),
            _ if finished.errors.contains("File too large") => Err(Failure::TooLarge),
            // Nothing here kills a job without saying so, which leaves a system short of memory.
            KILLED => Err(io::Error::other("the system killed the program").into()),
            126 | 127 => Err(io::Error::other("the program does not start").into()),
            _ => Ok(finished),
        }
    }

    #[cfg(test)]
    pub fn for_test(folder: &Path, space: u64) -> Self {
        fs::create_dir_all(folder.join("source")).unwrap();
        fs::create_dir_all(folder.join("work/tmp")).unwrap();
        Self {
            folder: folder.to_owned(),
            deadline: Cell::new(Instant::now() + Duration::from_mins(1)),
            space: Cell::new(space),
            unpacked: Cell::new(None),
            chosen: None,
        }
    }

    /// Removes everything in `work/` whose name does not fit the pattern. What a program left there may
    /// be made to do harm, such as folders nested without end, so this happens in the sandbox too.
    pub fn clear_all_but(&self, kept: &str) -> Result<(), Failure> {
        let sandbox = Sandbox {
            source: &self.source(),
            work: &self.work(),
            largest_file: 0,
            drivers: &[],
        };
        let what = [".", "-mindepth", "1", "-maxdepth", "1", "!", "-name", kept];
        let args = [&what[..], &["-exec", "rm", "-rf", "--", "{}", "+"]].concat();
        // Not `run`, which would stop it because the folder is full.
        let must_stop = || self.is_cancelled() || self.is_out_of_time();
        match sandbox.run("find", &args, must_stop)? {
            Ended::ByItself(finished) if finished.code == 0 => Ok(()),
            Ended::Stopped if self.is_cancelled() => Err(Failure::Cancelled),
            // Only a file that was made for it leaves something that cannot be removed.
            _ => Err(Failure::TooLarge),
        }
    }

    fn is_cancelled(&self) -> bool {
        self.folder.join("cancel").exists() || !self.folder.exists()
    }

    /// Tells the worker how much is coming, and waits until it has reserved twice that much.
    fn wait_for_space(&self, bytes: u64) -> Result<(), Failure> {
        // What was unpacked stays on the disk, so it counts once, beside the space for the work.
        let announced = bytes.saturating_add(self.unpacked.get().unwrap_or(0).div_ceil(2));
        self.wait_for("size.json", "go", announced)?;
        self.space.set(bytes.saturating_mul(2).saturating_add(SMALL_FILES));
        Ok(())
    }

    fn wait_for(&self, name: &str, answer: &str, bytes: u64) -> Result<(), Failure> {
        write_json(&self.folder, name, &json!({"bytes": bytes}))?;
        let start = Instant::now();
        while !self.folder.join(answer).exists() {
            if self.is_cancelled() {
                return Err(Failure::Cancelled);
            }
            thread::sleep(Duration::from_millis(200));
        }
        self.deadline.set(self.deadline.get() + start.elapsed());
        Ok(())
    }
}

/// Counts what is on the disk, because some programs make files with large holes. Files may come
/// and go while it looks.
fn space_used(folder: &Path) -> io::Result<u64> {
    const BLOCK: u64 = 512;
    let mut bytes = 0;
    let is_gone = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(folder) {
            Err(error) if is_gone(&error) => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let about = match entry.metadata() {
                Err(error) if is_gone(&error) => continue,
                about => about?,
            };
            bytes += about.blocks() * BLOCK;
            if about.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    Ok(bytes)
}

fn write_json(folder: &Path, name: &str, value: &Value) -> io::Result<()> {
    write(folder, name, value.to_string().as_bytes())
}

/// The worker never sees a half-written file, because it gets its name last.
pub fn write(folder: &Path, name: &str, content: &[u8]) -> io::Result<()> {
    let unfinished = folder.join(format!(".{name}.unfinished"));
    fs::write(&unfinished, content)?;
    fs::rename(unfinished, folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_small_files_count_together() {
        let folder = tempfile::tempdir().unwrap();
        let script = "for i in $(seq 100); do head -c 100000 /dev/zero > tmp/$i; done; sleep 20";
        let result = Tools::for_test(folder.path(), 1_000_000).run("bash", &["-c", script]);
        assert!(matches!(result, Err(Failure::TooLarge)));
    }

    #[test]
    fn a_part_that_runs_out_of_time_leaves_time_for_the_rest() {
        let folder = tempfile::tempdir().unwrap();
        let tools = Tools::for_test(folder.path(), 1_000_000);
        let part = tools.within(Duration::from_millis(200), || tools.run("sleep", &["20"]));
        assert!(matches!(part, Err(Failure::Refused(_))));
        assert!(!tools.is_out_of_time());
        assert!(tools.run("true", &[]).is_ok());
    }

    #[test]
    fn a_folder_that_cannot_be_measured_counts_as_full() {
        let folder = tempfile::tempdir().unwrap();
        let script =
            "cd tmp; name=$(printf 'x%.0s' $(seq 200)); for i in $(seq 30); do mkdir $name && cd $name; done; sleep 20";
        let result = Tools::for_test(folder.path(), 1_000_000).run("bash", &["-c", script]);
        assert!(matches!(result, Err(Failure::TooLarge)));
    }

    #[test]
    fn a_full_disk_is_noticed_although_the_program_reports_success() {
        let folder = tempfile::tempdir().unwrap();
        for message in ["No space left on device", "database or disk is full", "disk I/O error"] {
            let script = format!("echo 'write error: {message}' >&2");
            let result = Tools::for_test(folder.path(), 1_000_000).run("bash", &["-c", &script]);
            assert!(matches!(result, Err(Failure::Broken(_))), "{message}");
        }
    }

    #[test]
    fn folders_nested_without_end_can_be_cleared() {
        let folder = tempfile::tempdir().unwrap();
        let tools = Tools::for_test(folder.path(), 1_000_000_000);
        let script = "open F, '>layer-0.fgb'; chdir 'tmp'; for (1..20000) { mkdir 'd'; chdir 'd' }";
        tools.run("perl", &["-e", script]).ok();
        assert!(tools.work().join("tmp/d/d/d").exists());
        assert!(tools.clear_all_but("layer-*.fgb").is_ok());
        let left: Vec<_> = fs::read_dir(tools.work())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["layer-0.fgb"]);
    }
}
