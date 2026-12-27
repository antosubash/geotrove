//! Runs the converter on files from `tests/data` and on files that `fixtures/make.sh` makes from them.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{fs, thread};

use serde_json::{Value, json};
use tempfile::TempDir;

struct Converter {
    process: Child,
    scratch: TempDir,
}

impl Drop for Converter {
    fn drop(&mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
    }
}

fn start_process(scratch: &Path, time_limit: Option<u64>) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_geotrove-convert"));
    command.env("SCRATCH_DIR", scratch);
    if let Some(seconds) = time_limit {
        command.env("CONVERT_TIME_LIMIT_SECONDS", seconds.to_string());
    }
    command.spawn().unwrap()
}

impl Converter {
    fn start() -> Self {
        Self::with_time_limit(None)
    }

    fn with_time_limit(seconds: Option<u64>) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        Self {
            process: start_process(scratch.path(), seconds),
            scratch,
        }
    }

    fn restart(&mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
        self.process = start_process(self.scratch.path(), None);
    }

    /// Hands over a file as the worker does, with `job.json` last.
    fn submit(&self, file: &Path) -> Attempt {
        let name = file.file_name().unwrap().to_str().unwrap();
        let folder = self.scratch.path().join(name).join("1");
        let (kind, source) = match file.extension().unwrap().to_str() {
            Some("gpkg") => ("vector", "source.gpkg"),
            _ => ("raster", "source.tif"),
        };
        fs::create_dir_all(folder.join("source")).unwrap();
        fs::copy(file, folder.join("source").join(source)).unwrap();
        fs::write(folder.join("job.tmp"), json!({"kind": kind}).to_string()).unwrap();
        fs::rename(folder.join("job.tmp"), folder.join("job.json")).unwrap();
        Attempt { folder }
    }

    fn convert(&self, file: &Path) -> Attempt {
        let attempt = self.submit(file);
        attempt.go();
        attempt
    }

    fn refuses(&self, files: &[(PathBuf, &str)]) {
        let attempts: Vec<_> = files.iter().map(|(file, _)| self.convert(file)).collect();
        for (attempt, (file, reason)) in attempts.iter().zip(files) {
            let expected = json!({"ok": false, "reason": reason});
            assert_eq!(attempt.result(), expected, "{}", file.display());
        }
    }
}

struct Attempt {
    folder: PathBuf,
}

impl Attempt {
    fn go(&self) {
        fs::write(self.folder.join("go"), "").unwrap();
    }

    fn has(&self, name: &str) -> bool {
        self.folder.join(name).exists()
    }

    fn wait_for(&self, name: &str) {
        let start = Instant::now();
        while !self.has(name) {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{} has no {name}",
                self.folder.display()
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn json(&self, name: &str) -> Value {
        self.wait_for(name);
        serde_json::from_slice(&fs::read(self.folder.join(name)).unwrap()).unwrap()
    }

    fn result(&self) -> Value {
        let result = self.json("result.json");
        self.wait_for("stopped");
        result
    }

    fn meta(&self) -> Value {
        let result = self.result();
        assert_eq!(result["ok"], true, "{result}");
        result["meta"].clone()
    }

    fn output(&self, name: &str) -> String {
        self.folder.join("work").join(name).to_str().unwrap().to_owned()
    }
}

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/data")
        .join(name)
}

fn fixture(name: &str) -> PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fixtures");
            _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/make.sh");
            run(Command::new("bash").arg(script).arg(&folder));
            folder
        })
        .join(name)
}

fn run(command: &mut Command) -> Output {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    output
}

fn gdalinfo(file: &str) -> Value {
    let output = run(Command::new("gdalinfo").args(["-json", "-stats", "--config", "GDAL_PAM_ENABLED", "NO", file]));
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The values of all bands in the first pixel, which lies in the padding of all files used here.
fn corner(file: &str) -> Vec<String> {
    let output = run(Command::new("gdallocationinfo").args(["-valonly", file, "0", "0"]));
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn assert_close(value: &Value, expected: &[f64], tolerance: f64) {
    let values: Vec<f64> = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(values.len(), expected.len());
    for (value, expected) in values.iter().zip(expected) {
        assert!((value - expected).abs() < tolerance, "{values:?}");
    }
}

/// The layers of the tile at zoom 0, with the features in each.
fn layers_in_first_tile(file: &str) -> Vec<(String, Vec<Value>)> {
    let output = run(Command::new("tippecanoe-decode").args([file, "0", "0", "0"]));
    let tile: Value = serde_json::from_slice(&output.stdout).unwrap();
    let layer = |layer: &Value| {
        let name = layer["properties"]["layer"].as_str().unwrap().to_owned();
        (name, layer["features"].as_array().unwrap().clone())
    };
    tile["features"].as_array().unwrap().iter().map(layer).collect()
}

#[test]
fn a_utm_raster_is_put_on_the_web_map_grid() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("utm.tif"));
    let meta = attempt.meta();
    let output = attempt.output("raster.tif");
    let info = gdalinfo(&output);
    let band = &info["bands"][0];
    assert!(
        info["coordinateSystem"]["wkt"]
            .as_str()
            .unwrap()
            .contains("\"EPSG\",3857")
    );
    assert_eq!(band["block"], json!([256, 256]));
    assert_eq!(band["type"], "Float32");
    assert_eq!(band["noDataValue"], -9999.0);
    assert_eq!(corner(&output), ["-9999"]);

    assert_eq!(meta["dtype"], "float32");
    assert_eq!(meta["nodata"], -9999.0);
    assert_eq!(meta["alpha"], false);
    assert_eq!(meta["bands"], 1);
    assert_eq!(meta["maxzoom"], 11);
    assert_eq!(meta["minzoom"], 9);
    assert_eq!(info["metadata"]["TILING_SCHEME"]["ZOOM_LEVEL"], "11");
    assert_close(&meta["bounds"], &[15.397, 48.297, 15.905, 48.603], 0.002);
    assert_eq!(meta["source"]["crs"], "EPSG:32633");
    assert_eq!(meta["source"]["width"], 524);
    assert_eq!(meta["source"]["height"], 473);
    assert_close(&meta["source"]["pixel_size"], &[71.157, 71.157], 0.001);
}

#[test]
fn a_decimal_raster_without_no_data_gets_nan_in_the_padding() {
    let converter = Converter::start();
    for (file, min) in [(data("elevation-float32.tif"), 177.5), (fixture("nan.tif"), 177.5)] {
        let attempt = converter.convert(&file);
        let meta = attempt.meta();
        let output = attempt.output("raster.tif");
        assert_eq!(gdalinfo(&output)["bands"][0]["minimum"], min);
        assert_eq!(corner(&output), ["nan"]);
        assert_eq!(meta["nodata"], "NaN");
        let (low, high) = (meta["min"].as_f64().unwrap(), meta["max"].as_f64().unwrap());
        assert!(
            (180.0..190.0).contains(&low) && (625.0..640.0).contains(&high),
            "{meta}"
        );
    }
}

#[test]
fn whole_numbers_without_no_data_get_an_alpha_band() {
    let converter = Converter::start();
    // The padding does not count, so the range is that of the file which marks its empty pixels.
    let marked = converter.convert(&data("satellite-red-uint16.tif")).meta();
    for file in ["red-unmarked.tif", "red-uint32.tif", "red-int16.tif"] {
        let red = converter.convert(&fixture(file));
        let meta = red.meta();
        assert_eq!(meta["alpha"], true);
        assert_eq!(meta["bands"], 2);
        assert_eq!(meta["nodata"], Value::Null);
        assert_eq!(corner(&red.output("raster.tif")), ["0", "0"]);
        assert_eq!((&meta["min"], &meta["max"]), (&marked["min"], &marked["max"]), "{file}");
    }

    // Class codes and their colours survive.
    let classes = converter.convert(&fixture("classes-unmarked.tif"));
    assert_eq!(classes.meta()["min"], 10.0);
    let info = gdalinfo(&classes.output("raster.tif"));
    assert_eq!(info["bands"][0]["colorInterpretation"], "Palette");
    assert_eq!(info["bands"][1]["colorInterpretation"], "Alpha");
}

#[test]
fn a_no_data_value_that_the_pixels_cannot_hold_marks_nothing() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("impossible-no-data.tif"));
    assert_eq!(attempt.meta()["alpha"], true);
    assert_eq!(corner(&attempt.output("raster.tif")), ["0", "0"]);
}

#[test]
fn a_mask_becomes_an_alpha_band() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("masked.tif"));
    assert_eq!(attempt.meta()["alpha"], true);
    let info = gdalinfo(&attempt.output("raster.tif"));
    assert_eq!(info["bands"][1]["minimum"], 0.0);
    assert_eq!(info["bands"][1]["maximum"], 255.0);
}

fn value_at(file: &str, how: &str, longitude: f64, latitude: f64) -> f64 {
    let (longitude, latitude) = (longitude.to_string(), latitude.to_string());
    let output = run(Command::new("gdallocationinfo").args(["-valonly", how, file, &longitude, &latitude]));
    String::from_utf8(output.stdout).unwrap().trim().parse().unwrap()
}

#[test]
fn a_raster_across_longitude_180_keeps_its_detail() {
    let converter = Converter::start();
    // The names, the nearest zoom level, a latitude, and longitudes as the source counts them.
    let cases = [
        ("across-180.tif", 6, 5.0, [171.0, 179.5, 180.5, 189.0]),
        ("from-0-to-360.tif", 1, 40.0, [2.0, 170.0, 190.0, 358.0]),
    ];
    for (name, zoom, latitude, longitudes) in cases {
        let attempt = converter.convert(&fixture(name));
        let meta = attempt.meta();
        assert_eq!(meta["maxzoom"], zoom, "{name}");
        assert_close(&json!([meta["bounds"][0], meta["bounds"][2]]), &[-180.0, 180.0], 0.001);
        for longitude in longitudes {
            let source = fixture(name);
            let expected = value_at(source.to_str().unwrap(), "-geoloc", longitude, latitude);
            let on_map = if longitude > 180.0 {
                longitude - 360.0
            } else {
                longitude
            };
            let value = value_at(&attempt.output("raster.tif"), "-wgs84", on_map, latitude);
            // The nearest pixel may be a neighbour, and the terrain is steep.
            assert!(
                (value - expected).abs() < 60.0,
                "{name} at {longitude}: {value}, not {expected}"
            );
        }
    }
    let utm = converter.convert(&fixture("across-180-utm.tif"));
    assert_eq!(utm.meta()["maxzoom"], 9);
    for longitude in [179.9, -179.9] {
        let expected = value_at(
            fixture("across-180-utm.tif").to_str().unwrap(),
            "-wgs84",
            longitude,
            8.7,
        );
        let value = value_at(&utm.output("raster.tif"), "-wgs84", longitude, 8.7);
        assert!((value - expected).abs() < 60.0, "{longitude}: {value}, not {expected}");
    }
}

#[test]
fn a_raster_with_a_pole_ends_where_the_web_map_ends() {
    let converter = Converter::start();
    let world = converter.convert(&fixture("world.tif")).meta();
    assert_close(&world["bounds"], &[-180.0, -85.0511, 180.0, 85.0511], 0.001);
    assert_eq!(world["maxzoom"], 1);
    let pole = converter.convert(&fixture("pole.tif")).meta();
    assert_close(
        &json!([pole["bounds"][0], pole["bounds"][2], pole["bounds"][3]]),
        &[-180.0, 180.0, 85.0511],
        0.001,
    );
    assert!((45.0..55.0).contains(&pole["bounds"][1].as_f64().unwrap()), "{pole}");
    let near = converter.convert(&fixture("near-pole.tif")).meta();
    assert!((79.0..81.0).contains(&near["bounds"][1].as_f64().unwrap()), "{near}");
    converter.convert(&fixture("flat-pixels.tif")).meta();
    let past = converter.convert(&fixture("past-the-map.tif")).meta();
    assert_close(&past["bounds"], &[10.0, 83.5, 20.0, 85.0511], 0.01);
}

#[test]
fn only_bands_that_the_map_draws_are_kept() {
    let converter = Converter::start();
    let colour = converter.convert(&fixture("six-colour.tif")).meta();
    assert_eq!((&colour["bands"], &colour["source"]["bands"]), (&json!(3), &json!(6)));
    let five = converter.convert(&fixture("five.tif"));
    let meta = five.meta();
    assert_eq!((&meta["bands"], &meta["alpha"]), (&json!(2), &json!(true)));
}

#[test]
fn overviews_halve_each_time_whatever_the_source_has() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("own-overviews.tif"));
    attempt.meta();
    let info = gdalinfo(&attempt.output("raster.tif"));
    assert_eq!(info["size"], json!([1024, 1024]));
    assert_eq!(
        info["bands"][0]["overviews"],
        json!([{"size": [512, 512]}, {"size": [256, 256]}])
    );
}

#[test]
fn text_tags_are_emptied() {
    let converter = Converter::start();
    converter.convert(&fixture("latin-1.tif")).meta();
    let attempt = converter.convert(&fixture("accent.tif"));
    attempt.meta();
    let info = gdalinfo(&attempt.output("raster.tif"));
    assert!(!info["metadata"].to_string().contains("Zo"), "{}", info["metadata"]);
}

#[test]
fn the_announced_size_is_the_size_of_the_output() {
    let converter = Converter::start();
    let cases = [
        (data("elevation-float32.tif"), 4),
        (data("satellite-rgb-uint8.tif"), 1),
        (fixture("red-unmarked.tif"), 2),
    ];
    for (file, bytes) in cases {
        let attempt = converter.submit(&file);
        let announced = attempt.json("size.json")["bytes"].as_u64().unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(
            !Path::new(&attempt.output("raster.tif")).exists(),
            "started before `go`"
        );
        attempt.go();
        attempt.meta();
        let info = gdalinfo(&attempt.output("raster.tif"));
        let bands = info["bands"].as_array().unwrap().len() as u64;
        let size: [u64; 2] = serde_json::from_value(info["size"].clone()).unwrap();
        assert_eq!(announced, size[0] * size[1] * bands * bytes, "{}", file.display());
    }
}

#[test]
fn a_geopackage_keeps_every_layer_with_shapes() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("many.gpkg"));
    let meta = attempt.meta();
    let layers = meta["layers"].as_array().unwrap();
    let described: Vec<_> = layers
        .iter()
        .map(|layer| {
            let rows = layer["source"]["rows"].as_i64().unwrap();
            (
                layer["name"].as_str().unwrap(),
                layer["geometry"].as_str().unwrap(),
                rows,
            )
        })
        .collect();
    let expected = [
        ("countries", "polygon", 177),
        ("roads:2020", "line", 13),
        ("gaps", "mixed", 3),
        ("collection", "mixed", 1),
        ("curve", "line", 1),
        ("point", "point", 1),
    ];
    assert_eq!(described, expected);
    assert_close(&meta["bounds"], &[-180.0, -90.0, 180.0, 83.645], 0.001);
    assert_eq!(meta["minzoom"], 0);

    let tile = layers_in_first_tile(&attempt.output("vector.pmtiles"));
    let mut names: Vec<_> = tile.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["collection", "countries", "curve", "gaps", "point", "roads:2020"]
    );
    let count = |name| tile.iter().find(|layer| layer.0 == name).unwrap().1.len();
    assert_eq!(count("gaps"), 1);
    assert_eq!(count("collection"), 2);
}

#[test]
fn europe_is_moved_to_the_web_map() {
    let converter = Converter::start();
    let attempt = converter.convert(&data("europe.gpkg"));
    assert_eq!(
        attempt.json("size.json")["bytes"],
        5 * fs::metadata(data("europe.gpkg")).unwrap().len()
    );
    let meta = attempt.meta();
    assert_close(&meta["bounds"], &[-9.98, 34.92, 40.08, 80.66], 0.01);
    let places = &meta["layers"][1];
    assert_eq!(places["name"], "places");
    assert_eq!(places["fields"][2], json!({"name": "pop_max", "type": "number"}));
    assert_eq!(places["source"]["crs"], "EPSG:3035");
    assert_eq!(places["source"]["rows"], 48);
    assert_eq!(
        places["source"]["columns"][2],
        json!({"name": "pop_max", "type": "Integer64"})
    );
}

#[test]
fn a_few_shapes_far_apart_stay_where_they_are() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("stations.gpkg"));
    assert_eq!(attempt.meta()["maxzoom"], 14);
    let decoded = run(Command::new("tippecanoe-decode").args(["-z14", "-Z14", &attempt.output("vector.pmtiles")]));
    let decoded: Value = serde_json::from_slice(&decoded.stdout).unwrap();
    let layers = decoded["features"].as_array().unwrap().iter();
    let stations = layers.flat_map(|tile| tile["features"][0]["features"].as_array().unwrap());
    let mut count = 0;
    for station in stations {
        let degrees = |name: &str| station["properties"][name].as_f64().unwrap();
        // A metre is about 0.00001 degrees.
        assert_close(
            &station["geometry"]["coordinates"],
            &[degrees("LON"), degrees("LAT")],
            0.00002,
        );
        count += 1;
    }
    assert!(count >= 20, "{count}");

    let bend = converter.convert(&fixture("bend.gpkg")).meta();
    assert_eq!(bend["maxzoom"], 14);
    // Shapes as large as the world would need too many tiles.
    let europe = converter.convert(&data("europe.gpkg")).meta();
    assert!(
        (8..=10).contains(&europe["maxzoom"].as_u64().unwrap()),
        "{}",
        europe["maxzoom"]
    );
}

#[test]
fn shapes_past_longitude_180_have_bounds_where_they_are_drawn() {
    let converter = Converter::start();
    let past = converter.convert(&fixture("past-180.gpkg")).meta();
    assert_close(&past["bounds"], &[-170.0, -20.0, -160.0, -10.0], 0.001);
    let over = converter.convert(&fixture("over-180.gpkg")).meta();
    assert_close(&over["bounds"], &[-180.0, -20.0, 180.0, -10.0], 0.001);
}

#[test]
fn odd_names_and_binary_columns_are_no_problem() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("odd.gpkg"));
    let layer = &attempt.meta()["layers"][0];
    assert_eq!(
        layer["fields"],
        json!([{"name": "a, \"b\"", "type": "string"}, {"name": "POP_EST", "type": "number"}])
    );
    assert_eq!(
        layer["source"]["columns"][1],
        json!({"name": "photo", "type": "Binary"})
    );
    let tile = layers_in_first_tile(&attempt.output("vector.pmtiles"));
    assert!(
        tile[0]
            .1
            .iter()
            .any(|feature| feature["properties"]["a, \"b\""] == "Canada")
    );

    let dash = converter.convert(&fixture("dash.gpkg"));
    assert_eq!(dash.meta()["layers"][0]["name"], "-point");
    assert_eq!(layers_in_first_tile(&dash.output("vector.pmtiles"))[0].0, "-point");
}

#[test]
fn files_that_cannot_be_shown_are_refused_with_a_reason() {
    let converter = Converter::start();
    let no_system = "This file has no coordinate system";
    let not_a_geotiff = "This file is damaged or is not a GeoTIFF";
    let nothing = "This file has nothing to show on a map";
    converter.refuses(&[
        (fixture("no-crs.tif"), no_system),
        (fixture("drawing.tif"), no_system),
        (fixture("no-crs.gpkg"), no_system),
        (
            fixture("unplaced.tif"),
            "This file does not say where on the map it belongs",
        ),
        (fixture("truncated.tif"), not_a_geotiff),
        (fixture("zip.tif"), not_a_geotiff),
        (fixture("truncated.gpkg"), "This file is damaged or is not a GeoPackage"),
        (
            fixture("complex.tif"),
            "This file uses a pixel type that is not supported",
        ),
        (fixture("empty.tif"), nothing),
        (fixture("table.gpkg"), nothing),
        (
            fixture("metres.gpkg"),
            "This file has coordinates that are not on the Earth",
        ),
        (
            fixture("latin-1.gpkg"),
            "This file has a layer or column name that is not valid text (UTF-8)",
        ),
        (fixture("shapeless.gpkg"), nothing),
    ]);
}

#[test]
fn the_original_is_not_changed() {
    let converter = Converter::start();
    for (file, source) in [("europe.gpkg", "source.gpkg"), ("elevation-float32.tif", "source.tif")] {
        let attempt = converter.convert(&data(file));
        attempt.meta();
        let after = fs::read(attempt.folder.join("source").join(source)).unwrap();
        assert!(after == fs::read(data(file)).unwrap(), "{file}");
        assert_eq!(fs::read_dir(attempt.folder.join("source")).unwrap().count(), 1);
    }
}

#[test]
fn a_job_past_its_time_limit_is_refused() {
    let converter = Converter::with_time_limit(Some(0));
    converter.refuses(&[(data("europe.gpkg"), "This file takes too long to convert")]);
}

#[test]
fn a_cancelled_job_stops_without_a_result() {
    let converter = Converter::start();
    let attempt = converter.submit(&data("europe.gpkg"));
    attempt.wait_for("size.json");
    fs::write(attempt.folder.join("cancel"), "").unwrap();
    attempt.wait_for("stopped");
    assert!(!attempt.has("result.json"));
}

#[test]
fn cancel_is_answered_for_a_job_that_never_started() {
    let converter = Converter::start();
    let folder = converter.scratch.path().join("version/attempt");
    fs::create_dir_all(&folder).unwrap();
    let attempt = Attempt { folder };
    fs::write(attempt.folder.join("cancel"), "").unwrap();
    attempt.wait_for("stopped");
}

#[test]
fn a_restarted_converter_gives_up_what_it_had_begun() {
    let mut converter = Converter::start();
    let attempt = converter.submit(&data("europe.gpkg"));
    attempt.wait_for("size.json");
    assert!(!attempt.has("stopped"));
    converter.restart();
    attempt.wait_for("stopped");
    assert!(!attempt.has("result.json"));
    // New jobs still run.
    converter.convert(&data("elevation-float32.tif")).meta();
}
