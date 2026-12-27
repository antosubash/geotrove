mod support;

use std::fs;

use serde_json::json;
use support::{Attempt, Converter, data, fixture};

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
    let converter = Converter::start();
    let order = json!({"kind": "vector", "time_limit": 0});
    let attempt = converter.hand_over(&data("europe.gpkg"), "source.gpkg", &order);
    attempt.go();
    let expected = json!({"ok": false, "reason": "This file takes too long to convert"});
    assert_eq!(attempt.result(), expected);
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
