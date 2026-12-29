//! A whole dataset in one small picture, on a plain map.
mod support;

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use geotrove_tiles::{
    Archive, ColourBy, Ground, GroundLook, LayerPaint, Ramp, Style, Value, preview_window, raster_picture,
    vector_picture,
};
use object_store::local::LocalFileSystem;
use support::*;
use tempfile::TempDir;

const SEA: [u8; 3] = [1, 2, 200];
const LAND: [u8; 3] = [230, 231, 232];
const RED: [u8; 3] = [250, 10, 20];
const GREEN: [u8; 3] = [10, 250, 20];
const BLUE: [u8; 3] = [20, 10, 250];

static GROUND: LazyLock<Ground> = LazyLock::new(|| {
    let look = GroundLook {
        sea: SEA,
        land: LAND,
        borders: [100; 3],
    };
    Ground::new(include_str!("../../../app/resources/js/assets/world.json"), look).expect("the countries")
});

/// A picture that can be asked for the colour at a place.
struct Picture {
    rgba: Vec<u8>,
    left: f64,
    top: f64,
    span: f64,
}

fn world(longitude: f64, latitude: f64) -> (f64, f64) {
    let down = (1.0 - latitude.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0;
    ((longitude + 180.0) / 360.0, down)
}

impl Picture {
    /// `room` is the share that is free on each side.
    fn read(png: &[u8], [west, south, east, north]: [f64; 4], room: f64) -> Self {
        let (rgba, size) = decode(png);
        assert_eq!(size, (256, 256));
        assert!(
            rgba.chunks(4).all(|pixel| pixel[3] == 255),
            "a picture covers what is below it"
        );
        let ((left, top), (right, bottom)) = (world(west, north), world(east, south));
        let side = (right - left).max(bottom - top);
        let span = side * (1.0 + 2.0 * room);

        Self {
            rgba,
            left: (left + right - span) / 2.0,
            top: (top + bottom - span) / 2.0,
            span,
        }
    }

    fn at(&self, longitude: f64, latitude: f64) -> [u8; 3] {
        let (across, down) = world(longitude, latitude);
        let pixel = |place: f64, start: f64| ((place - start) / self.span * 256.0) as usize;
        self.pixel(pixel(across, self.left), pixel(down, self.top))
    }

    fn pixel(&self, col: usize, row: usize) -> [u8; 3] {
        let at = (row * 256 + col) * 4;
        self.rgba[at..at + 3].try_into().unwrap()
    }
}

/// This share of `over` on top of `under`, give or take what rounding does.
fn is_mix(got: [u8; 3], over: [u8; 3], under: [u8; 3], share: f64) -> bool {
    (0..3).all(|i| {
        let want = f64::from(over[i]) * share + f64::from(under[i]) * (1.0 - share);
        (f64::from(got[i]) - want).abs() <= 3.0
    })
}

fn tiles(dir: &Path, zoom: &str, layers: &[(&str, PathBuf)]) -> PathBuf {
    let target = dir.join("vector.pmtiles");
    let layers: Vec<String> = layers
        .iter()
        .map(|(name, file)| format!(r#"{{"file":"{}","layer":"{name}"}}"#, path(file)))
        .collect();
    let mut args = vec![
        "-q",
        zoom,
        "-r1",
        "--no-tile-size-limit",
        "--no-feature-limit",
        "-t",
        path(dir),
        "-o",
        path(&target),
    ];
    for layer in &layers {
        args.extend(["-L", layer]);
    }
    gdal("tippecanoe", &args);
    target
}

fn europe() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let source = data("europe.gpkg");
    let layers = ["countries", "places"].map(|name| {
        let file = dir.path().join(format!("{name}.fgb"));
        #[rustfmt::skip]
        gdal("ogr2ogr", &[
            "-if", "GPKG", "-f", "FlatGeobuf", "-t_srs", "EPSG:4326", "-nlt", "GEOMETRY",
            "-explodecollections", "-lco", "SPATIAL_INDEX=NO", path(&file), path(&source), name,
        ]);
        (name, file)
    });
    let target = tiles(dir.path(), "-z8", &layers);
    (dir, target)
}

/// One layer named `shapes` from GeoJSON shapes with the property `n`.
fn drawn_by_hand(zoom: &str, shapes: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shapes.geojson");
    let lines: Vec<String> = shapes
        .iter()
        .map(|(kind, corners)| {
            format!(
                r#"{{"type":"Feature","properties":{{"n":2.5}},"geometry":{{"type":"{kind}","coordinates":{corners}}}}}"#
            )
        })
        .collect();
    std::fs::write(&file, lines.join("\n")).unwrap();
    let target = tiles(dir.path(), zoom, &[("shapes", file)]);
    (dir, target)
}

async fn archive(file: &Path) -> Archive {
    let store = Arc::new(LocalFileSystem::new_with_prefix(file.parent().unwrap()).unwrap());
    Archive::open(store, "vector.pmtiles".into()).await.unwrap()
}

fn plain(name: &str, colour: [u8; 3]) -> LayerPaint {
    LayerPaint {
        name: name.to_owned(),
        colour,
        by: None,
    }
}

async fn picture(file: &Path, bounds: [f64; 4], layers: Vec<LayerPaint>) -> Picture {
    let png = vector_picture(&archive(file).await, bounds, layers, &GROUND)
        .await
        .unwrap()
        .expect("a picture");
    Picture::read(&png, bounds, 0.08)
}

/// All of what the test file shows, a little rounded.
const EUROPE: [f64; 4] = [-24.5, 34.5, 45.0, 71.0];

#[tokio::test]
async fn areas_and_points_lie_on_the_land_in_their_colours() {
    let (_dir, file) = europe();
    // The points come first in the list, and are still drawn above the areas.
    let drawn = picture(&file, EUROPE, vec![plain("places", RED), plain("countries", GREEN)]).await;

    assert_eq!(drawn.at(-20.0, 48.0), SEA);
    // Algeria is on the ground, but not in the file.
    assert_eq!(drawn.at(3.0, 33.0), LAND);
    // Central Germany, far from any of the cities.
    assert!(
        is_mix(drawn.at(10.0, 51.2), GREEN, LAND, 0.25),
        "{:?}",
        drawn.at(10.0, 51.2)
    );
    assert_eq!(drawn.at(16.3647, 48.2020), RED, "Vienna");
}

#[tokio::test]
async fn a_layer_takes_its_colours_from_a_column() {
    let (_dir, file) = europe();
    let colour_by = |by| LayerPaint {
        name: "countries".to_owned(),
        colour: BLUE,
        by: Some(by),
    };
    let categories = ColourBy::Categories {
        column: "NAME".to_owned(),
        stops: vec![
            (Value::Text("Germany".to_owned()), RED),
            (Value::Text("Spain".to_owned()), GREEN),
        ],
    };
    let drawn = picture(&file, EUROPE, vec![colour_by(categories)]).await;
    for (longitude, latitude, colour) in [(10.0, 51.2, RED), (-3.7, 40.4, GREEN), (19.5, 52.2, BLUE)] {
        let got = drawn.at(longitude, latitude);
        assert!(is_mix(got, colour, LAND, 0.6), "{longitude} {latitude}: {got:?}");
    }

    // About 83, 47 and 10 million people.
    let steps = ColourBy::Steps {
        column: "POP_EST".to_owned(),
        stops: vec![(40e6, GREEN), (60e6, RED)],
    };
    let drawn = picture(&file, EUROPE, vec![colour_by(steps)]).await;
    for (longitude, latitude, colour) in [(10.0, 51.2, RED), (-3.7, 40.4, GREEN), (15.5, 49.7, BLUE)] {
        let got = drawn.at(longitude, latitude);
        assert!(is_mix(got, colour, LAND, 0.6), "{longitude} {latitude}: {got:?}");
    }
}

#[tokio::test]
async fn lines_are_drawn_and_holes_stay_open() {
    let ring =
        "[[[15,48],[16,48],[16,49],[15,49],[15,48]],[[15.3,48.3],[15.3,48.7],[15.7,48.7],[15.7,48.3],[15.3,48.3]]]";
    let (_dir, file) = drawn_by_hand(
        "-z10",
        &[("Polygon", ring), ("LineString", "[[15.1,48.5],[15.6,48.5]]")],
    );
    let drawn = picture(&file, [15.0, 48.0, 16.0, 49.0], vec![plain("shapes", RED)]).await;

    assert!(is_mix(drawn.at(15.15, 48.15), RED, LAND, 0.25));
    assert_eq!(drawn.at(15.5, 48.5), RED);
    // Within the hole, and beside the line.
    assert_eq!(drawn.at(15.5, 48.4), LAND);
    assert_eq!(drawn.at(15.65, 48.5), LAND);

    // Another layer, or one that the file does not have, draws nothing.
    let other = picture(&file, [15.0, 48.0, 16.0, 49.0], vec![plain("other", RED)]).await;
    assert_eq!(other.at(15.5, 48.5), LAND);
}

#[tokio::test]
async fn shapes_across_the_edges_of_tiles_are_drawn_once() {
    // The corner of four tiles at every zoom level is where the equator meets the first meridian.
    let (_dir, file) = drawn_by_hand("-z10", &[("Polygon", "[[[-1,-1],[1,-1],[1,1],[-1,1],[-1,-1]]]")]);
    let drawn = picture(&file, [-1.0, -1.0, 1.0, 1.0], vec![plain("shapes", RED)]).await;

    for col in 40..216 {
        for row in 40..216 {
            let got = drawn.pixel(col, row);
            assert!(is_mix(got, RED, SEA, 0.25), "{col} {row}: {got:?}");
        }
    }
}

#[tokio::test]
async fn a_file_with_very_many_shapes_is_shown_in_its_whole_extent() {
    // 90,000 points in a square, and one line across its south, which they must not crowd out.
    let points: Vec<String> = (0..90_000)
        .map(|i| {
            format!(
                "[{},{}]",
                10.0 + f64::from(i % 300) / 60.0,
                45.0 + f64::from(i / 300) / 60.0
            )
        })
        .collect();
    let mut shapes: Vec<(&str, &str)> = points.iter().map(|point| ("Point", point.as_str())).collect();
    shapes.push(("LineString", "[[9.5,44.7],[15.5,44.7]]"));
    let bounds = [9.5, 44.5, 15.5, 50.0];
    let (_dir, file) = drawn_by_hand("-z7", &shapes);
    let drawn = picture(&file, bounds, vec![plain("shapes", RED)]).await;

    for (longitude, latitude) in [(10.5, 45.5), (10.5, 49.5), (14.5, 45.5), (14.5, 49.5)] {
        let coloured = (0..5)
            .flat_map(|east| (0..5).map(move |north| (east, north)))
            .map(|(east, north)| drawn.at(longitude + f64::from(east) * 0.05, latitude + f64::from(north) * 0.05))
            .filter(|colour| *colour != LAND && *colour != SEA)
            .count();
        assert!(coloured > 20, "{longitude} {latitude}: {coloured}");
    }
    assert_eq!(drawn.at(12.5, 44.7), RED);
}

#[tokio::test]
async fn a_single_point_is_shown_with_what_is_around_it() {
    let (_dir, file) = drawn_by_hand("-z10", &[("Point", "[15.5,48.5]")]);
    let archive = archive(&file).await;
    let png = vector_picture(&archive, [15.5, 48.5, 15.5, 48.5], vec![plain("shapes", RED)], &GROUND)
        .await
        .unwrap()
        .unwrap();
    let (rgba, _) = decode(&png);
    let at = |col: usize, row: usize| <[u8; 3]>::try_from(&rgba[(row * 256 + col) * 4..][..3]).unwrap();

    assert_eq!(at(128, 128), RED);
    assert_eq!(at(100, 128), LAND);

    let nowhere = vector_picture(&archive, [f64::NAN; 4], Vec::new(), &GROUND)
        .await
        .unwrap();
    assert!(nowhere.is_none());
}

#[tokio::test]
async fn a_raster_has_the_values_that_gdal_reads_and_land_around_it() {
    let (_dir, file) = ready("elevation-float32.tif", WHOLE);
    let cog = open(&file).await;
    let bounds = [15.3996, 48.3004, 15.8996, 48.6004];
    let style = Style {
        min: 150.0,
        max: 1000.0,
        ramp: Ramp::Grey,
        classes: Vec::new(),
        hidden: None,
    };
    let png = raster_picture(&cog, bounds, &style, &GROUND).await.unwrap().unwrap();
    let drawn = Picture::read(&png, bounds, 0.0);

    let (index, place) = preview_window(bounds, cog.levels()).unwrap();
    let level = cog.levels()[index];
    let reference = Reference::read(&file, index, level.width, level.height);
    for (col, row) in [(20, 100), (128, 128), (60, 180), (240, 60), (200, 200)] {
        let at = |start: f64, step: usize| (start + (step as f64 + 0.5) * place.scale) as usize;
        let value = reference.at(0, at(place.x0, col), at(place.y0, row));
        let want = ((value - 150.0) / 850.0 * 255.0).clamp(0.0, 255.0).round() as u8;
        assert_eq!(drawn.pixel(col, row), [want; 3], "{col} {row}: {value}");
    }
    // It is a little wider than high.
    assert_eq!(drawn.pixel(128, 2), LAND);
    assert!(
        raster_picture(&cog, [f64::NAN; 4], &style, &GROUND)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn a_raster_of_a_few_metres_lies_on_the_land_too() {
    // So close that the outlines of the countries are millions of pixels long.
    let place = ["-a_ullr", "16.37", "48.21", "16.37006", "48.20998"];
    let (_dir, _source, file) = changed("elevation-float32.tif", "gdal_translate", &place, WHOLE);
    let cog = open(&file).await;
    let style = Style {
        min: 0.0,
        max: 1.0,
        ramp: Ramp::Grey,
        classes: Vec::new(),
        hidden: None,
    };
    let bounds = [16.37, 48.20998, 16.37006, 48.21];
    let png = raster_picture(&cog, bounds, &style, &GROUND).await.unwrap().unwrap();
    let drawn = Picture::read(&png, bounds, 0.0);

    assert_eq!(drawn.pixel(128, 128), [255; 3]);
    assert_eq!(drawn.pixel(128, 1), LAND);
}

#[test]
fn text_that_is_no_map_makes_no_ground() {
    let look = GroundLook {
        sea: SEA,
        land: LAND,
        borders: SEA,
    };
    for text in ["", "{}", r#"{"type":"FeatureCollection","features":[]}"#] {
        assert!(Ground::new(text, look).is_none(), "{text}");
    }
}
