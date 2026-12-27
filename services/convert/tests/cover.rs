//! Covers areas of photos, such as faces, with solid blocks.

mod support;

use std::fs;

use image::RgbImage;
use serde_json::{Value, json};
use support::{Attempt, Converter, data};

const SIZES: [&str; 3] = ["full", "medium", "small"];

fn cover(photos: &[(&[u8], Value)]) -> (Converter, Attempt) {
    let converter = Converter::start();
    let folder = tempfile::tempdir().unwrap();
    let sources: Vec<_> = (0..photos.len()).map(|number| format!("{number}.jpg")).collect();
    let files: Vec<_> = sources
        .iter()
        .zip(photos)
        .map(|(name, (photo, _))| {
            let path = folder.path().join(name);
            fs::write(&path, photo).unwrap();
            (path, name.as_str())
        })
        .collect();
    let files: Vec<_> = files.iter().map(|(path, name)| (path.as_path(), *name)).collect();
    let areas: Vec<_> = photos.iter().map(|(_, areas)| json!({"areas": areas})).collect();
    let attempt = converter.hand_over_all("photos", &files, &json!({"kind": "cover", "photos": areas}));
    attempt.go();
    (converter, attempt)
}

fn sample(name: &str) -> Vec<u8> {
    fs::read(data("images").join(name)).unwrap()
}

fn copy_of(attempt: &Attempt, number: usize, size: &str) -> RgbImage {
    let file = fs::read(attempt.output(&format!("photos/{number}/{size}.jpg"))).unwrap();
    image::load_from_memory(&file).unwrap().to_rgb8()
}

/// Whether a pixel is black, but for what compression changes.
fn is_covered(photo: &RgbImage, x: u32, y: u32) -> bool {
    photo.get_pixel(x, y).0.iter().all(|&value| value < 24)
}

#[test]
fn every_pixel_inside_an_area_is_covered_in_every_size() {
    let areas = [[0.1, 0.2, 0.3, 0.5], [0.6, 0.6, 0.61, 0.62], [0.95, 0.9, 1.0, 1.0]];
    let (_converter, attempt) = cover(&[(&sample("colosseum.jpg"), json!(areas))]);
    assert_eq!(attempt.meta(), json!({"photos": [{"folder": "photos/0"}]}));

    for size in SIZES {
        let photo = copy_of(&attempt, 0, size);
        let (width, height) = (f64::from(photo.width()), f64::from(photo.height()));
        let mut seen = 0;
        for (x, y) in (0..photo.width()).flat_map(|x| (0..photo.height()).map(move |y| (x, y))) {
            // A pixel at the edge of a smaller copy also shows what is next to the area.
            let is_inside = |[left, top, right, bottom]: [f64; 4]| {
                f64::from(x) >= left * width + 1.0
                    && f64::from(x + 1) <= right * width - if right < 1.0 { 1.0 } else { 0.0 }
                    && f64::from(y) >= top * height + 1.0
                    && f64::from(y + 1) <= bottom * height - if bottom < 1.0 { 1.0 } else { 0.0 }
            };
            if areas.into_iter().any(is_inside) {
                seen += 1;
                assert!(
                    is_covered(&photo, x, y),
                    "{size} at {x}, {y}: {:?}",
                    photo.get_pixel(x, y)
                );
            }
        }
        assert!(seen > 1000, "{size}");
    }
}

#[test]
fn the_rest_of_a_photo_stays_as_it_was() {
    let photo = sample("colosseum.jpg");
    let (_converter, attempt) = cover(&[(&photo, json!([[0.1, 0.2, 0.3, 0.5]])), (&photo, json!([]))]);
    attempt.meta();
    let before = image::load_from_memory(&photo).unwrap().to_rgb8();
    for number in [0, 1] {
        let after = copy_of(&attempt, number, "full");
        assert_eq!(after.dimensions(), before.dimensions());
        let (mut sum, mut values) = (0, 0);
        for (x, y, pixel) in before.enumerate_pixels().filter(|(x, ..)| *x > 400) {
            for (a, b) in pixel.0.iter().zip(after.get_pixel(x, y).0) {
                sum += u64::from(a.abs_diff(b));
                values += 1;
            }
        }
        assert!(sum < values * 4, "{sum} of {values}");
    }
    assert!(!is_covered(&copy_of(&attempt, 1, "full"), 200, 250));
}

#[test]
fn as_many_areas_as_allowed_are_covered() {
    let third = 1.0 / 3.0;
    let mut areas = vec![[third, third, 2.0 * third, 2.0 * third]; 999];
    areas.push([0.0, 0.0, 0.1, 0.1]);
    let (_converter, attempt) = cover(&[(&sample("colosseum.jpg"), json!(areas))]);
    attempt.meta();
    assert!(is_covered(&copy_of(&attempt, 0, "full"), 20, 20));
}

#[test]
fn an_area_smaller_than_a_pixel_covers_that_pixel() {
    let (_converter, attempt) = cover(&[(&sample("colosseum.jpg"), json!([[0.5, 0.5, 0.50001, 0.50001]]))]);
    attempt.meta();
    let before = image::load_from_memory(&sample("colosseum.jpg")).unwrap().to_rgb8();
    let sum = |photo: &RgbImage| -> u32 { photo.get_pixel(512, 384).0.iter().map(|&value| u32::from(value)).sum() };
    assert!(sum(&copy_of(&attempt, 0, "full")) * 2 < sum(&before));
}

#[test]
fn a_photo_that_cannot_be_read_gets_no_copies_and_does_not_stop_the_others() {
    let photo = sample("speed-sign.jpg");
    let (_converter, attempt) = cover(&[
        (&photo[..photo.len() / 2], json!([[0.1, 0.1, 0.2, 0.2]])),
        (&photo, json!([])),
    ]);
    let reason = "This photo is damaged or is not a JPEG file";
    assert_eq!(
        attempt.meta(),
        json!({"photos": [{"reason": reason}, {"folder": "photos/1"}]})
    );
    assert_eq!(fs::read_dir(attempt.output("photos/0")).unwrap().count(), 0);
}

#[test]
fn areas_that_make_no_sense_never_end_as_a_covered_photo() {
    let photo = sample("speed-sign.jpg");
    let wrong = [
        json!([[0.1, 0.1, 1.2, 0.2]]),
        json!([[-0.1, 0.1, 0.2, 0.2]]),
        json!([[0.3, 0.1, 0.2, 0.2]]),
        json!([[0.1, 0.2, 0.2, 0.2]]),
        json!([[0.1, 0.1, 0.2]]),
        json!([[0.1, 0.1, null, 0.2]]),
        json!(null),
        json!(vec![[0.1, 0.1, 0.2, 0.2]; 1001]),
    ];
    for areas in wrong {
        let (_converter, attempt) = cover(&[(&photo, areas.clone())]);
        attempt.wait_for("stopped");
        assert!(!attempt.has("result.json"), "{areas}");
    }
}
