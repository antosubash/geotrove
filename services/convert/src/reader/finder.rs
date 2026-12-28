//! Runs the models that find faces and number plates. `models/export.py` makes their files.

use std::fs;
use std::io;
use std::num::NonZero;
use std::ops::Range;
use std::path::Path;
use std::thread;

use image::RgbImage;
use image::imageops::{self, FilterType};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};

use super::Refusal;
use super::photos::{Area, decode};

const LIBRARY: &str = "libonnxruntime.so";

/// What each model may have found, apart from what is most likely nothing.
#[derive(Default, Serialize, Deserialize)]
pub struct Found {
    /// By Grounding DINO.
    pub faces: Vec<Sight>,
    /// By OWLv2, as are people and vehicles.
    pub plates: Vec<Sight>,
    /// By RT-DETRv2, whose scores mean something else.
    pub more_plates: Vec<Sight>,
    pub people: Vec<Sight>,
    pub vehicles: Vec<Sight>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Sight {
    pub score: f64,
    pub area: Area,
}

/// Lower scores are left out, because each model gives one to hundreds of places in every photo.
const LEAST_SCORE: f32 = 0.05;

/// How a model wants the colours, from 0 to 1.
struct Colours {
    mean: [f32; 3],
    deviation: [f32; 3],
}

const IMAGENET: Colours = Colours {
    mean: [0.485, 0.456, 0.406],
    deviation: [0.229, 0.224, 0.225],
};
const CLIP: Colours = Colours {
    mean: [0.481_454_66, 0.457_827_5, 0.408_210_73],
    deviation: [0.268_629_54, 0.261_302_6, 0.275_777_1],
};
const PLAIN: Colours = Colours {
    mean: [0.0; 3],
    deviation: [1.0; 3],
};

/// `photo` is a clean copy, so it says nothing about how to turn it.
pub(super) fn find(photo: &str, models: &str) -> Result<Found, Refusal> {
    let (photo, _) = decode(&fs::read(photo)?)?;
    let models = Path::new(models);
    let runtime = start(models)?;
    Ok(look(&photo, models, &runtime).map_err(io::Error::other)?)
}

fn start(models: &Path) -> io::Result<Environment> {
    // Its own type of error cannot be used before the library is there.
    let library = ort::init_from(models.join(LIBRARY)).map_err(io::Error::other)?;
    library.with_telemetry(false).build().map_err(io::Error::other)
}

fn look(photo: &RgbImage, models: &Path, runtime: &Environment) -> ort::Result<Found> {
    let (width, height) = size_for_faces(photo.width(), photo.height());
    let input = pixels(photo, (width, height), (width, height), &IMAGENET);
    let faces = Answer::of(runtime, &models.join("faces.onnx"), (width, height), input, 1)?;

    // It sees a square, with the photo at the top left. Grey stands for nothing.
    const SQUARE: u32 = 960;
    let longest = photo.width().max(photo.height());
    let fitted = |side: u32| scaled(side, SQUARE, longest);
    let size = (fitted(photo.width()), fitted(photo.height()));
    let input = pixels(photo, size, (SQUARE, SQUARE), &CLIP);
    let shown = (
        f64::from(photo.width()) / f64::from(longest),
        f64::from(photo.height()) / f64::from(longest),
    );
    let things = Answer::of(runtime, &models.join("things.onnx"), (SQUARE, SQUARE), input, 6)?;

    const SIDE: u32 = 640;
    let input = pixels(photo, (SIDE, SIDE), (SIDE, SIDE), &PLAIN);
    let plates = Answer::of(runtime, &models.join("plates.onnx"), (SIDE, SIDE), input, 1)?;

    // The columns are the words in `models/export.py`.
    Ok(Found {
        faces: faces.sights(0..1, (1.0, 1.0)),
        plates: things.sights(0..1, shown),
        more_plates: plates.sights(0..1, (1.0, 1.0)),
        people: things.sights(1..2, shown),
        vehicles: things.sights(2..6, shown),
    })
}

fn scaled(side: u32, to: u32, from: u32) -> u32 {
    let side = f64::from(side) * f64::from(to) / f64::from(from);
    (side.round() as u32).max(1)
}

/// The model was made for photos whose shorter side is 800 pixels, or the longer one 1,333. Its file only takes
/// multiples of 32, and no side shorter than one of its windows. A long and narrow photo is therefore squeezed.
fn size_for_faces(width: u32, height: u32) -> (u32, u32) {
    const STEP: f64 = 32.0;
    let (width, height) = (f64::from(width), f64::from(height));
    let scale = (800.0 / width.min(height)).min(1333.0 / width.max(height));
    let side = |side: f64| ((side * scale / STEP).round() * STEP).max(416.0) as u32;
    (side(width), side(height))
}

/// The photo at `size`, at the top left of a `canvas`, one colour after the other.
fn pixels(photo: &RgbImage, size: (u32, u32), canvas: (u32, u32), colours: &Colours) -> Vec<f32> {
    // This filter also takes the mean of all pixels that become one, as the models saw it when they were trained.
    let photo = imageops::resize(photo, size.0, size.1, FilterType::Triangle);
    let mut values = Vec::with_capacity(canvas.0 as usize * canvas.1 as usize * 3);
    for (colour, (mean, deviation)) in colours.mean.iter().zip(colours.deviation).enumerate() {
        for y in 0..canvas.1 {
            for x in 0..canvas.0 {
                let value = photo
                    .get_pixel_checked(x, y)
                    .map_or(0.5, |pixel| f32::from(pixel.0[colour]) / 255.0);
                values.push((value - mean) / deviation);
            }
        }
    }
    values
}

struct Answer {
    /// One row for each place.
    scores: Vec<f32>,
    columns: usize,
    /// The middle, width and height of each place, from 0 to 1.
    boxes: Vec<f32>,
}

impl Answer {
    /// Loads a model for one photo only, so that no two are in the memory together.
    fn of(
        runtime: &Environment,
        model: &Path,
        (width, height): (u32, u32),
        input: Vec<f32>,
        columns: usize,
    ) -> ort::Result<Self> {
        // More add little, and each takes memory of its own.
        let threads = thread::available_parallelism().map_or(1, NonZero::get).min(8);
        let mut session = Session::builder(runtime)?
            .with_intra_threads(threads)?
            .commit_from_file(model)?;
        let input = Tensor::from_array(([1, 3, height as usize, width as usize], input))?;
        let outputs = session.run(ort::inputs!["photo" => input])?;
        let (_, scores) = outputs["scores"].try_extract_tensor::<f32>()?;
        let (_, boxes) = outputs["boxes"].try_extract_tensor::<f32>()?;
        let places = boxes.len() / 4;
        // A model that gives no numbers has not looked, which must not pass for a photo without faces.
        let is_usable = places > 0
            && boxes.len() % 4 == 0
            && scores.len() == places * columns
            && scores.iter().chain(boxes).all(|value| value.is_finite());
        if !is_usable {
            return Err(ort::Error::new("the answer of a model makes no sense"));
        }
        Ok(Self {
            columns,
            scores: scores.to_vec(),
            boxes: boxes.to_vec(),
        })
    }

    /// The places where the best of some columns is not too low. `shown` is the part of the canvas that the photo fills.
    fn sights(&self, columns: Range<usize>, shown: (f64, f64)) -> Vec<Sight> {
        let rows = self
            .scores
            .chunks_exact(self.columns)
            .zip(self.boxes.as_chunks::<4>().0);
        rows.filter_map(|(scores, &place)| {
            let score = scores.get(columns.clone())?.iter().copied().fold(0.0, f32::max);
            let [x, y, width, height] = place.map(f64::from);
            let area = Area(
                ((x - width / 2.0) / shown.0).clamp(0.0, 1.0),
                ((y - height / 2.0) / shown.1).clamp(0.0, 1.0),
                ((x + width / 2.0) / shown.0).clamp(0.0, 1.0),
                ((y + height / 2.0) / shown.1).clamp(0.0, 1.0),
            );
            (score >= LEAST_SCORE && area.is_inside()).then_some(Sight {
                score: score.into(),
                area,
            })
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    #[test]
    fn a_library_that_does_not_load_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(LIBRARY), "nothing").unwrap();
        assert!(start(folder.path()).is_err());
    }

    #[test]
    fn the_size_for_faces_fits_the_file_of_the_model() {
        for (size, expected) in [
            ((1024, 768), (1056, 800)),
            ((768, 1024), (800, 1056)),
            ((8000, 4000), (1344, 672)),
            ((1, 1), (800, 800)),
            ((20_000, 1000), (1344, 416)),
        ] {
            assert_eq!(size_for_faces(size.0, size.1), expected, "{size:?}");
        }
    }

    #[test]
    fn a_photo_is_put_at_the_top_left_with_its_colours_apart() {
        let photo = RgbImage::from_pixel(4, 2, Rgb([255, 0, 51]));
        let values = pixels(&photo, (2, 1), (2, 2), &PLAIN);
        assert_eq!(values, [1.0, 1.0, 0.5, 0.5, 0.0, 0.0, 0.5, 0.5, 0.2, 0.2, 0.5, 0.5]);
    }

    #[test]
    fn places_are_measured_from_the_photo_and_not_from_the_canvas() {
        let answer = Answer {
            scores: vec![0.9, 0.0, 0.01, 0.6, 0.3, 0.0],
            columns: 2,
            // The last one is below the photo, which fills the upper half.
            boxes: vec![0.5, 0.25, 0.2, 0.1, 0.1, 0.1, 0.4, 0.1, 0.5, 0.8, 0.1, 0.1],
        };
        let sights = answer.sights(0..1, (1.0, 0.5));
        assert_eq!(sights.len(), 1);
        let Area(left, top, right, bottom) = sights[0].area;
        for (value, expected) in [(left, 0.4), (top, 0.4), (right, 0.6), (bottom, 0.6)] {
            assert!((value - expected).abs() < 1e-6, "{value}");
        }
        // Cut off at the edge.
        assert!(answer.sights(1..2, (1.0, 0.5))[0].area.0.abs() < 1e-9);
    }
}
