//! A whole raster in one small picture.
mod support;

use geotrove_tiles::{Class, Ramp, Style, preview, preview_window, read_window};
use support::*;

/// `elevation-float32.tif` as GDAL describes it.
const BOUNDS: [f64; 4] = [15.3996, 48.3004, 15.8996, 48.6004];

fn style() -> Style {
    Style {
        min: 150.0,
        max: 1000.0,
        ramp: Ramp::Grey,
        classes: Vec::<Class>::new(),
    }
}

#[tokio::test]
async fn the_values_are_those_that_gdal_reads_at_the_same_places() {
    for source in [
        "elevation-float32.tif",
        "satellite-red-uint16.tif",
        "landcover-classes-uint8.tif",
    ] {
        let (_dir, file) = ready(source, HAS_NODATA);
        let cog = open(&file).await;
        let bounds = bounds_of(&file);
        let (index, place) = preview_window(bounds, cog.levels()).unwrap();
        // Reading the full raster for so small a picture would take far too long on a large one.
        assert!((1.0..2.0).contains(&place.scale), "{source}: {}", place.scale);
        let level = cog.levels()[index];
        let read = read_window(&cog, index, place).await.unwrap();
        let reference = Reference::read(&file, index, level.width, level.height);

        let mut compared = 0;
        for row in 0..256 {
            for col in 0..256 {
                let (alpha, got) = pixel(&read, col, row);
                if alpha == 0 {
                    continue;
                }
                let at = |start: f64, step: usize| (start + (step as f64 + 0.5) * place.scale) as usize;
                let want = reference.at(0, at(place.x0, col), at(place.y0, row));
                assert!(same(got, want), "{source}, level {index}, {col},{row}: {got} != {want}");
                compared += 1;
            }
        }
        assert!(compared > 10_000, "{source}: {compared}");
    }
}

#[tokio::test]
async fn the_box_fills_the_picture() {
    let (_dir, file) = ready("elevation-float32.tif", WHOLE);
    let cog = open(&file).await;
    let shows = async |bounds| {
        let (index, place) = preview_window(bounds, cog.levels()).unwrap();
        let read = read_window(&cog, index, place).await.unwrap();
        move |col: usize, row: usize| read.alpha()[row * 256 + col] > 0
    };

    let whole = shows(BOUNDS).await;
    assert!(
        [(3, 128), (252, 128), (128, 128), (128, 16), (128, 239)]
            .iter()
            .all(|&(col, row)| whole(col, row))
    );
    // It is a little wider than high.
    assert!(!whole(128, 6) && !whole(128, 249));

    // Three times as wide, so the raster is the middle third, with more room above and below it.
    let [west, south, east, north] = BOUNDS;
    let wide = shows([west - 0.5, south, east + 0.5, north]).await;
    assert!(
        [(90, 128), (165, 128), (128, 95), (128, 160)]
            .iter()
            .all(|&(col, row)| wide(col, row))
    );
    assert!(
        ![(80, 128), (175, 128), (128, 80), (128, 175)]
            .iter()
            .any(|&(col, row)| wide(col, row))
    );
}

#[tokio::test]
async fn it_is_a_picture_or_nothing() {
    let (_dir, file) = ready("elevation-float32.tif", HAS_NODATA);
    let cog = open(&file).await;
    let drawn = preview(&cog, BOUNDS, &style()).await.unwrap().unwrap();
    assert_eq!(decode(&drawn.png).1, (256, 256));

    // The box is that of the picture: as wide as the raster, and higher by the room above and below it.
    let [west, south, east, north] = drawn.bounds;
    assert!((west - BOUNDS[0]).abs() < 1e-6 && (east - BOUNDS[2]).abs() < 1e-6);
    // In metres on the web map it is as high as wide.
    let metres = |latitude: f64| latitude.to_radians().tan().asinh().to_degrees();
    assert!((metres(north) - metres(south) - (east - west)).abs() < 1e-6);
    let (above, below) = (metres(north) - metres(BOUNDS[3]), metres(BOUNDS[1]) - metres(south));
    assert!(above > 0.02 && (above - below).abs() < 1e-6, "{above} {below}");

    // No data there, no area, and more than the map can show.
    assert!(
        preview(&cog, [100.0, 0.0, 101.0, 1.0], &style())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        preview(&cog, [15.6, 48.4, 15.6, 48.4], &style())
            .await
            .unwrap()
            .is_some()
    );
    assert!(preview(&cog, [f64::NAN; 4], &style()).await.unwrap().is_none());
    preview(&cog, [-180.0, -90.0, 180.0, 90.0], &style()).await.unwrap();
}

/// The place of the data in degrees, as GDAL says.
fn bounds_of(file: &std::path::Path) -> [f64; 4] {
    let info: String = gdal("gdalinfo", &["-json", path(file)]);
    let extent = info.split("\"wgs84Extent\"").nth(1).unwrap();
    let numbers: Vec<f64> = extent
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter_map(|text| text.parse().ok())
        .take(8)
        .collect();
    let of = |odd: usize| numbers.iter().skip(odd).step_by(2).copied();
    [
        of(0).fold(f64::MAX, f64::min),
        of(1).fold(f64::MAX, f64::min),
        of(0).fold(f64::MIN, f64::max),
        of(1).fold(f64::MIN, f64::max),
    ]
}
