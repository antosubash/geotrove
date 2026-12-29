mod support;

use std::fs;
use std::process::Command;

use serde_json::{Value, json};
use support::{Converter, assert_close, data, fixture, layers_in_first_tile, run};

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
    assert_eq!(meta["complete_from"], 0);
    let too_small: Vec<_> = layers.iter().map(|layer| &layer["too_small"]).collect();
    // One part of North Korea is a triangle half a metre wide.
    assert_eq!(too_small, [1, 0, 0, 0, 0, 0]);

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
fn every_point_of_a_small_layer_shows_when_zoomed_out() {
    let converter = Converter::start();
    let attempt = converter.convert(&data("europe.gpkg"));
    assert_eq!(attempt.meta()["layers"][1]["source"]["rows"], 48);
    let tile = layers_in_first_tile(&attempt.output("vector.pmtiles"));
    let places = tile.iter().find(|layer| layer.0 == "places").unwrap();
    assert_eq!(places.1.len(), 48);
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
            &[degrees("lon"), degrees("lat")],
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

/// GDAL reads a number that does not fit its column's type, such as 100000 in a `SMALLINT`. A copy
/// with that type would cut it.
#[test]
fn a_number_too_large_for_its_column_is_drawn_as_the_file_holds_it() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("oversized.gpkg"));
    attempt.meta();
    let tile = layers_in_first_tile(&attempt.output("vector.pmtiles"));
    let properties = &tile[0].1[0]["properties"];
    assert_eq!(properties["small"], 100_000);
    assert_eq!(properties["single"], 0.1);
    assert_eq!(properties["flag"], true);
}

#[test]
fn columns_of_types_that_gdal_leaves_out_are_drawn() {
    let converter = Converter::start();
    let attempt = converter.convert(&fixture("other-types.gpkg"));
    let fields = attempt.meta()["layers"][0]["fields"].clone();
    let kinds: Vec<(&str, &str)> = fields
        .as_array()
        .unwrap()
        .iter()
        .map(|field| (field["name"].as_str().unwrap(), field["type"].as_str().unwrap()))
        .collect();
    assert_eq!(kinds[1..3], [("big", "number"), ("price", "number")]);
    let tile = layers_in_first_tile(&attempt.output("vector.pmtiles"));
    let drawn = tile[0]
        .1
        .iter()
        .find(|shape| shape["properties"]["name"] == "b")
        .unwrap();
    assert_eq!(drawn["properties"]["big"], 9_000_000_000_i64);
    assert_eq!(drawn["properties"]["code"], "007");
}

#[test]
fn a_value_that_would_be_read_as_another_one_is_refused() {
    let converter = Converter::start();
    let misfit = |column: &str| {
        format!("This file has a value in the column “{column}” that does not fit the type of the column")
    };
    let (count, height, open, note) = (misfit("count"), misfit("height"), misfit("open"), misfit("note"));
    let date = "This file has a date or time that cannot be read";
    converter.refuses(&[
        (fixture("medium-overflow.gpkg"), &count),
        (fixture("small-overflow.gpkg"), &count),
        (fixture("fraction.gpkg"), &count),
        (fixture("text-as-number.gpkg"), &height),
        (fixture("not-boolean.gpkg"), &open),
        (fixture("blob-as-text.gpkg"), &note),
        (fixture("bad-date.gpkg"), date),
        (fixture("bad-time.gpkg"), date),
        (fixture("nul-in-text.gpkg"), &note),
        (fixture("time-in-date.gpkg"), &misfit("day")),
        (fixture("slashed-time.gpkg"), &misfit("day")),
        (fixture("line-break-bad.gpkg"), &misfit("two\nlines")),
        (fixture("other-misfit.gpkg"), &misfit("big")),
        (fixture("other-rounded.gpkg"), &misfit("price")),
        (fixture("longer-names.gpkg"), "This file has too many columns"),
        (fixture("longer-unnamed.gpkg"), "This file has too many columns"),
    ]);
    for good in ["long-names.gpkg", "line-break-good.gpkg", "utf-16.gpkg"] {
        converter.convert(&fixture(good)).meta();
    }
    converter.convert(&fixture("values.gpkg")).meta();
}

#[test]
fn a_layer_that_cannot_be_read_is_not_left_out_without_a_word() {
    let converter = Converter::start();
    converter.refuses(&[(
        fixture("view.gpkg"),
        "This file has a layer that cannot be read, such as a view. Save it as a table and upload the file again",
    )]);
}

#[test]
fn a_view_without_shapes_that_cannot_be_read_is_left_alone() {
    let converter = Converter::start();
    let meta = converter.convert(&fixture("stale-view.gpkg")).meta();
    assert_eq!(meta["layers"].as_array().unwrap().len(), 2);
}
