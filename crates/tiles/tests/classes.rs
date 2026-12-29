mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use geotrove_tiles::{Class, Cog, Level, Ramp, Style, tile};
use support::*;

fn style(classes: Vec<Class>) -> Style {
    Style {
        min: 0.0,
        max: 100.0,
        ramp: Ramp::Viridis,
        classes,
        hidden: None,
    }
}

/// A colour of its own for each value, none of them from the file's colour table.
fn colour_of(value: f64) -> [u8; 3] {
    let code = value as u8;
    [1, code, 255 - code]
}

fn classes(values: impl IntoIterator<Item = f64>) -> Vec<Class> {
    let class = |value| Class {
        value,
        colour: colour_of(value),
    };
    values.into_iter().map(class).collect()
}

/// Draws every full-resolution tile and returns each pixel inside the raster with the value GDAL reads there.
async fn drawn_pixels(cog: &Cog, file: &Path, style: &Style) -> Vec<(f64, [u8; 4])> {
    let level: Level = cog.levels()[0];
    let reference = Reference::read(file, 0, level.width, level.height);
    let mut drawn = Vec::new();
    for (x, y) in tiles_over(&level) {
        let png = tile(cog, level.zoom, x, y, style).await.unwrap();
        let pixels = png.map_or_else(|| vec![0; 256 * 256 * 4], |png| decode(&png).0);
        for (index, rgba) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let col = i64::from(x) * 256 - level.left as i64 + (index % 256) as i64;
            let row = i64::from(y) * 256 - level.top as i64 + (index / 256) as i64;
            if (0..reference.width as i64).contains(&col) && (0..reference.height as i64).contains(&row) {
                drawn.push((reference.at(0, col as usize, row as usize), *rgba));
            }
        }
    }
    drawn
}

/// The values of a land cover file, but for 0, which means no data.
fn codes(file: &Path, level: Level) -> BTreeSet<u8> {
    let reference = Reference::read(file, 0, level.width, level.height);
    (0..level.height as usize)
        .flat_map(|row| (0..level.width as usize).map(move |col| (col, row)))
        .map(|(col, row)| reference.at(0, col, row) as u8)
        .filter(|&code| code != 0)
        .collect()
}

#[tokio::test]
async fn each_class_gets_its_chosen_colour() {
    let (_dir, file) = ready("landcover-classes-uint8.tif", HAS_NODATA);
    let cog = open(&file).await;
    let codes = codes(&file, cog.levels()[0]);
    assert!(codes.len() > 3, "{codes:?}");
    let style = style(classes(codes.iter().copied().map(f64::from)));

    let mut seen = BTreeSet::new();
    for (value, rgba) in drawn_pixels(&cog, &file, &style).await {
        if value == 0.0 {
            assert_eq!(rgba[3], 0);
            continue;
        }
        let [r, g, b] = colour_of(value);
        assert_eq!(rgba, [r, g, b, 255], "class {value}");
        seen.insert(value as u8);
    }
    assert_eq!(seen, codes);
}

#[tokio::test]
async fn values_without_a_class_and_empty_pixels_are_transparent() {
    let (_dir, file) = ready("landcover-classes-uint8.tif", HAS_NODATA);
    let cog = open(&file).await;
    let codes = codes(&file, cog.levels()[0]);
    let left_out = *codes.first().unwrap();
    // 0 is the no-data value of the file: a class for it must not fill the empty pixels.
    let listed = codes.iter().copied().filter(|&code| code != left_out).chain([0]);
    let style = style(classes(listed.map(f64::from)));

    let mut alphas = BTreeMap::new();
    for (value, rgba) in drawn_pixels(&cog, &file, &style).await {
        alphas.entry(value as u8).or_insert_with(BTreeSet::new).insert(rgba[3]);
    }

    assert!(alphas.contains_key(&0), "the file has no empty pixel");
    for (code, alpha) in alphas {
        let want = if code == 0 || code == left_out { 0 } else { 255 };
        assert_eq!(alpha, BTreeSet::from([want]), "class {code}");
    }
}

#[tokio::test]
async fn a_hidden_value_of_a_range_is_transparent() {
    let (_dir, file) = ready("landcover-classes-uint8.tif", HAS_NODATA);
    let cog = open(&file).await;
    let hidden = *codes(&file, cog.levels()[0]).first().unwrap();
    let style = Style {
        hidden: Some(f64::from(hidden)),
        ..style(Vec::new())
    };

    let mut alphas = BTreeMap::new();
    for (value, rgba) in drawn_pixels(&cog, &file, &style).await {
        alphas.entry(value as u8).or_insert_with(BTreeSet::new).insert(rgba[3]);
    }

    for (code, alpha) in alphas {
        let want = if code == 0 || code == hidden { 0 } else { 255 };
        assert_eq!(alpha, BTreeSet::from([want]), "value {code}");
    }
}

#[tokio::test]
async fn a_colour_image_of_wide_values_hides_where_all_its_bands_hold_the_value() {
    let three_bands = ["-b", "1", "-b", "1", "-b", "1", "-colorinterp", "red,green,blue"];
    let (_dir, _, file) = changed("satellite-red-uint16.tif", "gdal_translate", &three_bands, HAS_NODATA);
    let cog = open(&file).await;
    let level = cog.levels()[0];
    let shown = drawn_pixels(&cog, &file, &style(Vec::new())).await;
    let hidden = shown.iter().find(|(_, rgba)| rgba[3] == 255).expect("a pixel").0;

    let style = Style {
        hidden: Some(hidden),
        ..style(Vec::new())
    };
    let drawn = drawn_pixels(&cog, &file, &style).await;

    assert!(drawn.iter().any(|(_, rgba)| rgba[3] == 255), "{level:?}");
    for (value, rgba) in drawn {
        if value == hidden {
            assert_eq!(rgba[3], 0, "{value}");
        }
    }

    // Where one band holds another value, the pixel stays.
    let mut other = three_bands.to_vec();
    other.extend(["-scale_3", "0", "60000", "1", "60001"]);
    let (_dir, _, file) = changed("satellite-red-uint16.tif", "gdal_translate", &other, HAS_NODATA);
    let cog = open(&file).await;
    let drawn = drawn_pixels(&cog, &file, &style).await;
    assert!(drawn.iter().any(|(value, rgba)| *value == hidden && rgba[3] == 255));
}

#[tokio::test]
async fn classes_on_a_float_raster_match_only_the_exact_value() {
    let (_dir, file) = ready("elevation-float32.tif", DECIMAL);
    let cog = open(&file).await;
    let level = cog.levels()[0];
    let reference = Reference::read(&file, 0, level.width, level.height);
    let value = (0..level.width as usize)
        .map(|col| reference.at(0, col, level.height as usize / 2))
        .find(|v| !v.is_nan() && v.fract() != 0.0)
        .expect("a height between whole numbers");
    // The classes next to it would match if values were rounded to whole numbers.
    let exact = style(classes([value]));
    let near = style(classes([value.floor(), value.ceil(), value + 0.001]));

    let mut matched = 0;
    for (got, rgba) in drawn_pixels(&cog, &file, &exact).await {
        assert_eq!(rgba[3] == 255, got == value, "{got} against {value}");
        matched += usize::from(got == value);
    }
    assert!(matched > 0);
    for (got, rgba) in drawn_pixels(&cog, &file, &near).await {
        assert!(rgba[3] == 0 || got == value.floor() || got == value.ceil(), "{got}");
    }
}

#[tokio::test]
async fn a_class_matches_a_value_that_a_32_bit_raster_holds_rounded() {
    let (_dir, _, file) = changed(
        "elevation-float32.tif",
        "gdal_translate",
        &["-scale", "0", "10000", "0.1", "0.1"],
        DECIMAL,
    );
    let cog = open(&file).await;

    let drawn = drawn_pixels(&cog, &file, &style(classes([0.1]))).await;

    assert!(drawn.iter().any(|(value, _)| !value.is_nan()));
    for (value, rgba) in drawn {
        let [r, g, b] = colour_of(0.1);
        let want = if value.is_nan() { [0; 4] } else { [r, g, b, 255] };
        assert_eq!(rgba, want, "{value}");
    }
}

#[tokio::test]
async fn a_colour_image_ignores_classes() {
    let (_dir, file) = ready("satellite-rgb-uint8.tif", HAS_NODATA);
    let cog = open(&file).await;
    let level = cog.levels()[0];
    let with = style(classes([0.0, 100.0]));

    for (x, y) in tiles_over(&level) {
        let plain = tile(&cog, level.zoom, x, y, &style(Vec::new())).await.unwrap();
        assert_eq!(tile(&cog, level.zoom, x, y, &with).await.unwrap(), plain, "{x}/{y}");
    }
}
