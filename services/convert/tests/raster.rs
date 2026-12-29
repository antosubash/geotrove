mod support;

use std::path::Path;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use support::{Converter, assert_close, corner, data, fixture, gdalinfo, value_at};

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
fn degrees_are_understood_whatever_they_count_from() {
    let converter = Converter::start();
    let shifted = converter.convert(&fixture("tokyo.tif"));
    let bounds = shifted.meta()["bounds"].clone();
    assert_close(&bounds, &[139.7484, 35.7000, 139.7550, 35.7032], 0.0002);
    let source = fixture("tokyo.tif");
    for (longitude, latitude) in [(139.7485, 35.7031), (139.7549, 35.7001)] {
        let expected = value_at(source.to_str().unwrap(), "-wgs84", longitude, latitude);
        let value = value_at(&shifted.output("raster.tif"), "-wgs84", longitude, latitude);
        assert!((value - expected).abs() < 30.0, "{value}, not {expected}");
    }

    let hair = converter.convert(&fixture("hair-past-180.tif"));
    assert!(hair.json("size.json")["bytes"].as_u64().unwrap() < 10_000_000);
    assert_close(&hair.meta()["bounds"], &[-180.0, 0.0, -170.0, 10.0], 0.001);

    let reversed = converter.convert(&fixture("east-to-west.tif"));
    assert_close(&reversed.meta()["bounds"], &[10.0, 44.4, 16.0, 48.0], 0.001);
    let source = fixture("east-to-west.tif");
    for longitude in [10.5, 15.5] {
        let expected = value_at(source.to_str().unwrap(), "-wgs84", longitude, 46.0);
        let value = value_at(&reversed.output("raster.tif"), "-wgs84", longitude, 46.0);
        assert!((value - expected).abs() < 30.0, "{value}, not {expected}");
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
    // The pole, which is endlessly far away, does not blur the other edges.
    let north = converter.convert(&fixture("north.tif")).meta();
    assert_close(&north["bounds"], &[-30.0, 0.0, 50.0, 85.0511], 0.001);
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
    assert_eq!(info["size"], json!([768, 512]));
    assert_eq!(
        info["bands"][0]["overviews"],
        json!([{"size": [384, 256]}, {"size": [192, 128]}])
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
fn a_geotiff_that_names_another_file_for_its_overviews_is_refused() {
    const REASON: &str =
        "This file names another file for its overviews. Save it without them, because the map gets its own";
    Converter::start().refuses(&[
        (fixture("other-overviews.tif"), REASON),
        (fixture("other-overviews.zip"), REASON),
    ]);
}

#[test]
fn a_colour_table_gives_classes_of_the_values_that_are_in_the_file() {
    let converter = Converter::start();
    let meta = converter.convert(&data("landcover-classes-uint8.tif")).meta();
    let classes = meta["classes"].as_array().expect("classes");
    let info = gdalinfo(data("landcover-classes-uint8.tif").to_str().unwrap());
    let table = &info["bands"][0]["colorTable"]["entries"];

    assert!((2..12).contains(&classes.len()), "{meta}");
    for class in classes {
        let value = class["value"].as_f64().unwrap() as usize;
        let [red, green, blue] = [0, 1, 2].map(|at| table[value][at].as_u64().unwrap());
        assert_eq!(class["colour"], format!("#{red:02x}{green:02x}{blue:02x}"), "{value}");
        assert_eq!(class["label"], Value::Null);
    }
    // No class for the value of pixels without data.
    assert!(classes.iter().all(|class| class["value"] != 0.0));

    // Numbers that measure something have none.
    let measured = converter.convert(&data("elevation-float32.tif")).meta();
    assert_eq!(measured.get("classes"), None);
    let counted = converter.convert(&data("satellite-red-uint16.tif")).meta();
    assert_eq!(counted.get("classes"), None);
}

/// A `.vat.dbf` with these rows of value, count and name.
fn table_of(folder: &Path, rows: &str) -> std::path::PathBuf {
    let csv = folder.join("values.csv");
    std::fs::write(&csv, format!("VALUE,COUNT,Class_Name\n{rows}")).unwrap();
    std::fs::write(folder.join("values.csvt"), "Integer,Integer,String").unwrap();
    let table = folder.join("values.dbf");
    support::run(
        std::process::Command::new("ogr2ogr")
            .args(["-f", "ESRI Shapefile"])
            .arg(&table)
            .arg(&csv),
    );
    table
}

/// The classes of a file with these files beside it.
fn classes_with(converter: &Converter, name: &str, file: &Path, beside: &[(&Path, &str)]) -> Value {
    let files = [&[(file, "source.tif")], beside].concat();
    let attempt = converter.hand_over_all(name, &files, &json!({"kind": "raster"}));
    attempt.go();
    attempt.meta()["classes"].clone()
}

fn named(classes: &Value) -> Vec<(f64, Option<&str>)> {
    let classes = classes.as_array().map(Vec::as_slice).unwrap_or_default();
    classes
        .iter()
        .map(|class| (class["value"].as_f64().unwrap(), class["label"].as_str()))
        .collect()
}

#[test]
fn a_table_beside_a_file_names_the_values_that_are_in_it() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    // One row for each value of a byte, of which few are in use, and one that is older than the pixels.
    let rows: String = (0..256)
        .map(|value| match value {
            10 => "10,5,Trees\n".to_owned(),
            40 => "40,3,Crops\n".to_owned(),
            _ => format!("{value},0,\n"),
        })
        .collect();
    let table = table_of(folder.path(), &rows);
    let landcover = data("landcover-classes-uint8.tif");

    let classes = classes_with(&converter, "a", &landcover, &[(&table, "source.tif.vat.dbf")]);

    // Values that the table does not know are drawn all the same.
    let expected = [
        (10.0, Some("Trees")),
        (30.0, None),
        (40.0, Some("Crops")),
        (50.0, None),
        (60.0, None),
        (80.0, None),
    ];
    assert_eq!(named(&classes), expected);
}

#[test]
fn a_saved_histogram_does_not_hide_values() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let saved = folder.path().join("source.tif.aux.xml");
    let counts: Vec<&str> = (0..256).map(|value| if value == 10 { "7" } else { "0" }).collect();
    let xml = format!(
        "<PAMDataset><PAMRasterBand band=\"1\"><Histograms><HistItem><HistMin>-0.5</HistMin>\
         <HistMax>255.5</HistMax><BucketCount>256</BucketCount><IncludeOutOfRange>0</IncludeOutOfRange>\
         <Approximate>0</Approximate><HistCounts>{}</HistCounts></HistItem></Histograms></PAMRasterBand>\
         </PAMDataset>",
        counts.join("|")
    );
    std::fs::write(&saved, xml).unwrap();
    let landcover = data("landcover-classes-uint8.tif");

    let classes = classes_with(&converter, "a", &landcover, &[(&saved, "source.tif.aux.xml")]);

    assert_eq!(classes.as_array().map(Vec::len), Some(6), "{classes}");
}

#[test]
fn a_table_of_wider_values_must_list_every_one() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let wide = folder.path().join("wide.tif");
    support::run(
        std::process::Command::new("gdal_translate")
            .args(["-q", "-ot", "UInt16"])
            .arg(data("landcover-classes-uint8.tif"))
            .arg(&wide),
    );
    let all = "10,1,Trees\n30,1,Grass\n40,1,Crops\n50,1,Built\n60,1,Bare\n80,1,Water\n";
    let table = table_of(folder.path(), all);
    let classes = classes_with(&converter, "all", &wide, &[(&table, "source.tif.vat.dbf")]);
    assert_eq!(named(&classes).len(), 6, "{classes}");
    assert_eq!(named(&classes)[1], (30.0, Some("Grass")));

    std::fs::remove_file(&table).unwrap();
    let table = table_of(folder.path(), &all.replace("50,1,Built\n", ""));
    let classes = classes_with(&converter, "one-missing", &wide, &[(&table, "source.tif.vat.dbf")]);
    assert_eq!(classes, Value::Null);
}

#[test]
fn signed_bytes_are_counted_one_value_at_a_time() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let signed = folder.path().join("signed.tif");
    // The codes 10 to 80 become -100 to -30, and the pixels without data -110.
    support::run(
        std::process::Command::new("gdal_translate")
            .args([
                "-q",
                "-ot",
                "Int8",
                "-scale",
                "0",
                "80",
                "-110",
                "-30",
                "-a_nodata",
                "-110",
            ])
            .arg(data("landcover-classes-uint8.tif"))
            .arg(&signed),
    );

    // A file of signed bytes has no colour table, so what is beside it says that the values are themes.
    let about = folder.path().join("about.aux.xml");
    let xml = "<PAMDataset><PAMRasterBand band=\"1\"><Metadata><MDI key=\"RepresentationType\">THEMATIC</MDI>\
        </Metadata></PAMRasterBand></PAMDataset>";
    std::fs::write(&about, xml).unwrap();

    let classes = classes_with(&converter, "a", &signed, &[(&about, "source.tif.aux.xml")]);

    let values: Vec<f64> = named(&classes).iter().map(|(value, _)| *value).collect();
    assert_eq!(values, [-100.0, -80.0, -70.0, -60.0, -50.0, -30.0]);
}

#[test]
fn counts_that_were_never_made_lose_no_names() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let table = table_of(folder.path(), "10,0,Trees\n40,0,Crops\n");
    let landcover = data("landcover-classes-uint8.tif");

    let classes = classes_with(&converter, "a", &landcover, &[(&table, "source.tif.vat.dbf")]);

    assert_eq!(named(&classes)[0], (10.0, Some("Trees")));
    assert_eq!(named(&classes)[2], (40.0, Some("Crops")));
}

#[test]
fn values_too_large_to_tell_apart_give_no_classes() {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let large = folder.path().join("large.tif");
    // Every code becomes 100000000 or a little more, which 32-bit decimals round together.
    support::run(
        std::process::Command::new("gdal_translate")
            .args(["-q", "-ot", "UInt32", "-scale", "0", "1", "100000000", "100000001"])
            .arg(data("landcover-classes-uint8.tif"))
            .arg(&large),
    );
    let table = table_of(folder.path(), "100000000,1,Trees\n");

    let classes = classes_with(&converter, "a", &large, &[(&table, "source.tif.vat.dbf")]);

    assert_eq!(classes, Value::Null);
}
