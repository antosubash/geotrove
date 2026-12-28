//! The values of a raster at one place, compared with those that GDAL finds there.
mod support;

use geotrove_tiles::values_at;
use support::*;

/// What GDAL finds at each place, band after band.
fn reference(file: &std::path::Path, places: &[(f64, f64)]) -> Vec<Vec<f64>> {
    let input: String = places
        .iter()
        .map(|(longitude, latitude)| format!("{longitude} {latitude}\n"))
        .collect();
    let answer = gdal_with_input("gdallocationinfo", &["-xml", "-wgs84", path(file)], &input);
    let reports = answer.split("</Report>").take(places.len());
    reports
        .map(|report| {
            let values = report.split("<Value>").skip(1);
            values
                .map(|value| value.split('<').next().unwrap().parse().unwrap())
                .collect()
        })
        .collect()
}

#[tokio::test]
async fn the_values_are_those_that_gdal_finds() {
    // The last of each is the band that says where data is, if there is one.
    for (source, empty_pixels, bands, nodata) in [
        ("elevation-float32.tif", DECIMAL, 1, f64::NAN),
        ("elevation-float32.tif", WHOLE, 1, f64::NAN),
        ("satellite-red-uint16.tif", HAS_NODATA, 1, 0.0),
        ("satellite-rgb-uint8.tif", HAS_NODATA, 3, 0.0),
        ("landcover-classes-uint8.tif", HAS_NODATA, 1, 0.0),
    ] {
        let (_dir, file) = ready(source, empty_pixels);
        let cog = open(&file).await;
        let [west, south, east, north] = bounds_of(&file);
        let mut random = Random(7);
        let mut within = |from: f64, to: f64| from + (to - from) * (random.below(1_000_000) as f64 + 0.5) / 1e6;
        let places: Vec<_> = (0..200).map(|_| (within(west, east), within(south, north))).collect();

        let (mut empty, mut full) = (0, 0);
        for (&(longitude, latitude), want) in places.iter().zip(reference(&file, &places)) {
            let got = values_at(&cog, longitude, latitude).await.unwrap();
            let at = format!("{source} at {longitude} {latitude}: {got:?}, not {want:?}");
            let got = got.expect(&at);
            assert_eq!(got.len(), bands, "{at}");
            let covered = want.get(bands).is_none_or(|&alpha| alpha != 0.0);
            for (got, &want) in got.iter().zip(&want) {
                match got {
                    Some(got) => {
                        assert!(covered && (got - want).abs() <= want.abs() * 1e-6, "{at}");
                        full += 1;
                    }
                    None => {
                        assert!(!covered || same(want, nodata) || want.is_nan(), "{at}");
                        empty += 1;
                    }
                }
            }
        }
        assert!(full > 50, "{source}: {full} full, {empty} empty");
        for (longitude, latitude) in [
            (west - 0.01, south),
            (east + 0.01, south),
            (west, north + 0.01),
            (west, south - 0.01),
        ] {
            assert_eq!(values_at(&cog, longitude, latitude).await.unwrap(), None, "{source}");
        }
    }
}

#[tokio::test]
async fn a_place_that_no_map_shows_is_outside() {
    let (_dir, _, file) = changed(
        "elevation-float32.tif",
        "gdal_translate",
        &["-a_ullr", "-180", "85", "180", "-85"],
        DECIMAL,
    );
    let cog = open(&file).await;
    assert!(values_at(&cog, 10.0, 0.0).await.unwrap().is_some());
    // The map ends before the poles. The nearest pixel would be a wrong answer.
    for (longitude, latitude) in [
        (10.0, 89.0),
        (10.0, -89.0),
        (200.0, 0.0),
        (f64::NAN, 0.0),
        (0.0, f64::INFINITY),
    ] {
        assert_eq!(values_at(&cog, longitude, latitude).await.unwrap(), None);
    }
}

#[tokio::test]
async fn a_colour_without_red_is_not_empty() {
    // Zero stands for no data in this file.
    let (_dir, _, file) = changed(
        "satellite-rgb-uint8.tif",
        "gdal_translate",
        &[
            "-b",
            "1",
            "-b",
            "2",
            "-b",
            "3",
            "-scale_1",
            "0",
            "255",
            "0",
            "0",
            "-a_nodata",
            "0",
        ],
        HAS_NODATA,
    );
    let cog = open(&file).await;
    let [west, south, east, north] = bounds_of(&file);
    let values = values_at(&cog, (west + east) / 2.0, (south + north) / 2.0)
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(values[..], [Some(0.0), Some(1.0..), Some(1.0..)]),
        "{values:?}"
    );
}

/// Every pixel holds `values`, and has an alpha band after them if `alpha` says how opaque it is.
async fn plain(kind: &str, values: &[&str], alpha: Option<&str>) -> Option<Vec<Option<f64>>> {
    let dir = tempfile::tempdir().unwrap();
    let (source, target) = (dir.path().join("source.tif"), dir.path().join("raster.tif"));
    let bands = (values.len() + usize::from(alpha.is_some())).to_string();
    let mut args = vec![
        "-q",
        "-ot",
        kind,
        "-outsize",
        "600",
        "600",
        "-bands",
        &bands,
        "-a_srs",
        "EPSG:4326",
    ];
    args.extend(["-a_ullr", "10", "50", "11", "49"]);
    args.extend(values.iter().copied().chain(alpha).flat_map(|value| ["-burn", value]));
    if alpha.is_some() {
        args.extend(["-co", "ALPHA=YES"]);
    }
    args.push(path(&source));
    gdal("gdal_create", &args);
    convert(&source, &target, if alpha.is_some() { &[] } else { HAS_NODATA });

    values_at(&open(&target).await, 10.5, 49.5).await.unwrap()
}

#[tokio::test]
async fn special_values_come_as_they_are() {
    assert_eq!(plain("Float32", &["0.1"], None).await, Some(vec![Some(0.1)]));
    assert_eq!(plain("Float32", &["inf"], None).await, Some(vec![Some(f64::INFINITY)]));
}

#[tokio::test]
async fn an_alpha_band_has_no_value_of_its_own() {
    let seen = plain("Byte", &["7", "8", "9"], Some("255")).await;
    assert_eq!(seen, Some(vec![Some(7.0), Some(8.0), Some(9.0)]));
    let unseen = plain("Byte", &["7", "8", "9"], Some("0")).await;
    assert_eq!(unseen, Some(vec![None; 3]));
}
