//! Runs the converter on files from `tests/data` and on files that `fixtures/make.sh` makes from them.

// Each test file uses only some of this.
#![allow(dead_code)]

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{fs, thread};

use arrow_array::{ArrayRef, RecordBatch};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use serde_json::{Value, json};
use tempfile::TempDir;

pub struct Converter {
    process: Child,
    pub scratch: TempDir,
}

impl Drop for Converter {
    fn drop(&mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
    }
}

fn start_process(scratch: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_geotrove-convert"))
        .env("SCRATCH_DIR", scratch)
        .spawn()
        .unwrap()
}

impl Converter {
    pub fn start() -> Self {
        let scratch = tempfile::tempdir().unwrap();
        Self {
            process: start_process(scratch.path()),
            scratch,
        }
    }

    pub fn restart(&mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
        self.process = start_process(self.scratch.path());
    }

    /// Hands over a file as the worker does, with `job.json` last.
    pub fn submit(&self, file: &Path) -> Attempt {
        // The worker leaves out `format` for the two formats of the first slice.
        let (kind, source, format) = match file.extension().unwrap().to_str() {
            Some("gpkg") => ("vector", "source.gpkg", None),
            Some("zip") => ("vector", "source.zip", Some("shapefile")),
            Some("geojson") => ("vector", "source.geojson", Some("geojson")),
            Some("csv") => ("vector", "source.csv", Some("csv")),
            Some("parquet") => ("vector", "source.parquet", Some("parquet")),
            _ => ("raster", "source.tif", None),
        };
        let mut order = json!({"kind": kind});
        if let Some(format) = format {
            order["format"] = json!(format);
        }
        self.hand_over(file, source, &order)
    }

    /// Hands over an archive of photos.
    pub fn submit_photos(&self, archive: &Path) -> Attempt {
        self.hand_over(archive, "source.zip", &json!({"kind": "images"}))
    }

    pub fn hand_over(&self, file: &Path, source: &str, order: &Value) -> Attempt {
        self.hand_over_all(file.file_name().unwrap().to_str().unwrap(), &[(file, source)], order)
    }

    /// Hands over files with the names they get in `source/`.
    pub fn hand_over_all(&self, name: &str, files: &[(&Path, &str)], order: &Value) -> Attempt {
        let folder = self.scratch.path().join(name).join("1");
        fs::create_dir_all(folder.join("source")).unwrap();
        for (file, source) in files {
            fs::copy(file, folder.join("source").join(source)).unwrap();
        }
        fs::write(folder.join("job.tmp"), order.to_string()).unwrap();
        fs::rename(folder.join("job.tmp"), folder.join("job.json")).unwrap();
        Attempt { folder }
    }

    pub fn convert(&self, file: &Path) -> Attempt {
        let attempt = self.submit(file);
        attempt.go();
        attempt
    }

    pub fn refuses(&self, files: &[(PathBuf, &str)]) {
        let attempts: Vec<_> = files.iter().map(|(file, _)| self.convert(file)).collect();
        for (attempt, (file, reason)) in attempts.iter().zip(files) {
            let expected = json!({"ok": false, "reason": reason});
            assert_eq!(attempt.result(), expected, "{}", file.display());
        }
    }
}

pub struct Attempt {
    pub folder: PathBuf,
}

impl Attempt {
    /// Sets aside all the space that the job asks for, also to unpack an archive.
    pub fn go(&self) {
        fs::write(self.folder.join("unpack-go"), "").unwrap();
        fs::write(self.folder.join("go"), "").unwrap();
    }

    pub fn has(&self, name: &str) -> bool {
        self.folder.join(name).exists()
    }

    pub fn wait_for(&self, name: &str) {
        // Only guards against a hang. A table of a million rows took more than a minute on a
        // busy CI runner.
        self.wait_at_most(name, Duration::from_secs(180));
    }

    pub fn wait_at_most(&self, name: &str, limit: Duration) {
        let start = Instant::now();
        while !self.has(name) {
            assert!(start.elapsed() < limit, "{} has no {name}", self.folder.display());
            thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn json(&self, name: &str) -> Value {
        self.wait_for(name);
        serde_json::from_slice(&fs::read(self.folder.join(name)).unwrap()).unwrap()
    }

    pub fn result(&self) -> Value {
        let result = self.json("result.json");
        self.wait_for("stopped");
        result
    }

    pub fn meta(&self) -> Value {
        let result = self.result();
        assert_eq!(result["ok"], true, "{result}");
        result["meta"].clone()
    }

    pub fn output(&self, name: &str) -> String {
        self.folder.join("work").join(name).to_str().unwrap().to_owned()
    }
}

pub fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/data")
        .join(name)
}

pub fn fixture(name: &str) -> PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(make_fixtures).join(name)
}

/// Runs `make.sh` once for each test run. A runner that gives each test a process of its own, as
/// cargo-nextest does, must not have one test remove the files that another is reading.
fn make_fixtures() -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(concat!("fixtures-", env!("CARGO_CRATE_NAME")));
    let lock = File::create(folder.with_extension("lock")).unwrap();
    lock.lock().unwrap();
    let made = folder.with_extension("run");
    let run_id = std::env::var("NEXTEST_RUN_ID").ok();
    if run_id.is_none() || fs::read_to_string(&made).ok() != run_id {
        _ = fs::remove_dir_all(&folder);
        _ = fs::remove_file(&made);
        fs::create_dir_all(&folder).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/make.sh");
        run(Command::new("bash").arg(script).arg(&folder));
        if let Some(run_id) = run_id {
            fs::write(made, run_id).unwrap();
        }
    }
    folder
}

pub fn run(command: &mut Command) -> Output {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    output
}

pub fn gdalinfo(file: &str) -> Value {
    let output = run(Command::new("gdalinfo").args(["-json", "-stats", "--config", "GDAL_PAM_ENABLED", "NO", file]));
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The values of all bands in the first pixel, which lies in the padding of all files used here.
pub fn corner(file: &str) -> Vec<String> {
    let output = run(Command::new("gdallocationinfo").args(["-valonly", file, "0", "0"]));
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

pub fn assert_close(value: &Value, expected: &[f64], tolerance: f64) {
    let values: Vec<f64> = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(values.len(), expected.len());
    for (value, expected) in values.iter().zip(expected) {
        assert!((value - expected).abs() < tolerance, "{values:?}");
    }
}

/// The layers of the tile at zoom 0, with the features in each.
pub fn layers_in_first_tile(file: &str) -> Vec<(String, Vec<Value>)> {
    let output = run(Command::new("tippecanoe-decode").args([file, "0", "0", "0"]));
    let tile: Value = serde_json::from_slice(&output.stdout).unwrap();
    let layer = |layer: &Value| {
        let name = layer["properties"]["layer"].as_str().unwrap().to_owned();
        (name, layer["features"].as_array().unwrap().clone())
    };
    tile["features"].as_array().unwrap().iter().map(layer).collect()
}

pub fn value_at(file: &str, how: &str, longitude: f64, latitude: f64) -> f64 {
    let (longitude, latitude) = (longitude.to_string(), latitude.to_string());
    let output = run(Command::new("gdallocationinfo").args(["-valonly", how, file, &longitude, &latitude]));
    String::from_utf8(output.stdout).unwrap().trim().parse().unwrap()
}

/// A Parquet file of these columns, with this `geo` entry if it has one.
pub fn written<const N: usize>(name: &str, columns: [(&str, ArrayRef); N], geo: Option<Value>) -> PathBuf {
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let metadata = geo.map(|geo| vec![KeyValue::new("geo".to_owned(), geo.to_string())]);
    let settings = WriterProperties::builder().set_key_value_metadata(metadata).build();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("parquet");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    let mut writer = ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), Some(settings)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    path
}
