//! Decides what the models have found in a photo: which areas to cover, and where a person should look first.

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::images::read_one_within;
use crate::job::{Failure, Tools};
use crate::reader::FIND_AREAS;
use crate::reader::finder::{Found, Sight};
use crate::reader::photos::Area;

/// The image puts the models here, where the sandbox sees them too.
const MODELS: &str = "/usr/share/geotrove/models";

/// It takes about 15 seconds with 4 processor cores.
const TIME_PER_PHOTO: Duration = Duration::from_mins(10);

/// Chosen in the trial that the plan for image collections describes.
const FACE: Limits = Limits {
    least: 0.2,
    largest: 0.6,
    // A photo of nothing but one face.
    certain: 0.5,
};
const PLATE: Limits = Limits {
    least: 0.08,
    largest: 0.3,
    certain: f64::INFINITY,
};
const MORE_PLATE: Limits = Limits { least: 0.7, ..PLATE };
/// How much wider and higher an area gets on each side, as a share of its own size.
const MARGIN: f64 = 0.1;

/// Below these, what is covered may be something else. They and the limits below were set by looking at what they flag in
/// the photos of the trial. OWLv2 gives most people and vehicles a low score.
const SURE_FACE: f64 = 0.3;
const SURE_PLATE: f64 = 0.15;
const PERSON: f64 = 0.15;
const VEHICLE: f64 = 0.35;
/// The share of the photo's height from which a person or vehicle can show a face or a plate that someone could read.
const NEAR: f64 = 0.1;
/// Where one face is this small, others nearby are easily missed.
const SMALL_FACE: f64 = 0.04;
const EDGE: f64 = 0.005;

/// Which finds of a model count.
struct Limits {
    least: f64,
    /// A larger find, as a share of the photo, is nearly always the whole photo or the whole car. It is not covered,
    /// only doubtful.
    largest: f64,
    /// From this score on, the size does not matter.
    certain: f64,
}

impl Limits {
    fn is_found(&self, sight: &Sight) -> bool {
        sight.score >= self.least
    }

    fn is_too_large(&self, sight: &Sight) -> bool {
        size(sight.area) > self.largest && sight.score < self.certain
    }
}

/// Which model looked, for the record of a run.
#[derive(Serialize, Deserialize)]
pub struct Model {
    name: String,
    version: String,
}

pub fn models() -> io::Result<Vec<Model>> {
    installed(Path::new(MODELS))
}

/// Without this list there are no models either, and no photo may pass for one that they looked at.
fn installed(folder: &Path) -> io::Result<Vec<Model>> {
    let list = fs::read(folder.join("models.json"))
        .map_err(|error| io::Error::other(format!("the models are not installed: {error}")))?;
    let models: Vec<Model> = serde_json::from_slice(&list)?;
    if models.is_empty() {
        return Err(io::Error::other("the list of models is empty"));
    }
    Ok(models)
}

#[derive(Default, Serialize)]
pub struct Decision {
    pub areas: Vec<Covered>,
    pub unsure: Vec<Unsure>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Covered {
    pub edges: Area,
    shows: Shows,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Shows {
    Face,
    Plate,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Unsure {
    edges: Area,
    reason: Reason,
}

/// Why a person should look at a place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    /// It is covered, but may be neither a face nor a plate.
    LowScore,
    PersonWithoutFace,
    VehicleWithoutPlate,
    SmallFace,
    /// At the edge of the photo.
    CutOffFace,
    /// Not covered, because it fills so much of the photo that it is hardly ever a face or a plate.
    TooLarge,
}

/// Looks for faces and plates in `photo`, a path in the sandbox. The inner error says why this photo cannot be used.
pub fn find(tools: &Tools, photo: &str) -> Result<Result<Decision, String>, Failure> {
    // A model that does not run says nothing about the photo, so this is no reason to give up on it.
    let broken = || io::Error::other("the models do not run").into();
    let found = read_one_within(tools, TIME_PER_PHOTO, broken, &[FIND_AREAS, photo, MODELS])?;
    Ok(found.map(|found| decide(&found)))
}

fn decide(found: &Found) -> Decision {
    let faces = joined(&found.faces, &FACE);
    let mut plates = joined(&found.plates, &PLATE);
    // A plate that the second model is sure of is no longer doubtful.
    for plate in joined(&found.more_plates, &MORE_PLATE) {
        match plates.iter_mut().find(|known| overlap(known.area, plate.area) > SAME) {
            Some(known) => {
                known.area = around(known.area, plate.area);
                known.score = known.score.max(plate.score);
            }
            None => plates.push(plate),
        }
    }

    let mut unsure = Vec::new();
    let mut doubt = |edges: Area, reason: Reason| unsure.push(Unsure { edges, reason });
    for &Sight { score, area } in &faces {
        let Area(left, top, right, bottom) = area;
        if score < SURE_FACE {
            doubt(grown(area), Reason::LowScore);
        }
        if left < EDGE || top < EDGE || right > 1.0 - EDGE || bottom > 1.0 - EDGE {
            doubt(grown(area), Reason::CutOffFace);
        }
        if (right - left).max(bottom - top) < SMALL_FACE {
            doubt(grown(area), Reason::SmallFace);
        }
    }
    for plate in plates.iter().filter(|plate| plate.score < SURE_PLATE) {
        doubt(grown(plate.area), Reason::LowScore);
    }
    for person in without(&found.people, PERSON, &faces) {
        doubt(person, Reason::PersonWithoutFace);
    }
    for vehicle in without(&found.vehicles, VEHICLE, &plates) {
        doubt(vehicle, Reason::VehicleWithoutPlate);
    }

    // One place for each kind, also when both models saw the same plate.
    let too_large = |sights: &[(&[Sight], &Limits)]| {
        let dropped = sights.iter().flat_map(|&(sights, limits)| {
            let is_dropped = |sight: &&Sight| limits.is_found(sight) && limits.is_too_large(sight);
            sights.iter().filter(is_dropped).map(|sight| sight.area)
        });
        dropped.reduce(around)
    };
    let dropped = [
        too_large(&[(&found.faces, &FACE)]),
        too_large(&[(&found.plates, &PLATE), (&found.more_plates, &MORE_PLATE)]),
    ];
    for edges in dropped.into_iter().flatten() {
        doubt(edges, Reason::TooLarge);
    }

    let covered = |shows| {
        move |sight: &Sight| Covered {
            edges: grown(sight.area),
            shows,
        }
    };
    Decision {
        areas: faces
            .iter()
            .map(covered(Shows::Face))
            .chain(plates.iter().map(covered(Shows::Plate)))
            .collect(),
        unsure,
    }
}

/// From this overlap on, two places show the same thing.
const SAME: f64 = 0.5;

/// Joins what was found more than once, best first. The joined area holds all of them, so that joining uncovers nothing.
fn joined(sights: &[Sight], limits: &Limits) -> Vec<Sight> {
    let mut sights: Vec<_> = sights
        .iter()
        .filter(|sight| limits.is_found(sight) && !limits.is_too_large(sight))
        .copied()
        .collect();
    sights.sort_by(|a, b| b.score.total_cmp(&a.score));
    // The first of each is kept as it was found, or an area could grow from one neighbour to the next.
    let mut joined: Vec<(Area, Sight)> = Vec::new();
    for sight in sights {
        match joined.iter_mut().find(|(first, _)| overlap(*first, sight.area) > SAME) {
            Some((_, known)) => known.area = around(known.area, sight.area),
            None => joined.push((sight.area, sight)),
        }
    }
    joined.into_iter().map(|(_, sight)| sight).collect()
}

/// The people or vehicles that are near enough, but on which nothing was found.
fn without(sights: &[Sight], least: f64, parts: &[Sight]) -> Vec<Area> {
    let mut sights: Vec<_> = sights.iter().filter(|sight| sight.score >= least).collect();
    sights.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut different: Vec<Area> = Vec::new();
    for sight in sights {
        if !different.iter().any(|&known| overlap(known, sight.area) > SAME) {
            different.push(sight.area);
        }
    }
    different.retain(|&Area(left, top, right, bottom)| {
        let is_on_it = |part: &Sight| {
            let (x, y) = middle(part.area);
            left <= x && x <= right && top <= y && y <= bottom
        };
        bottom - top >= NEAR && !parts.iter().any(is_on_it)
    });
    different
}

fn size(Area(left, top, right, bottom): Area) -> f64 {
    (right - left).max(0.0) * (bottom - top).max(0.0)
}

fn middle(Area(left, top, right, bottom): Area) -> (f64, f64) {
    (f64::midpoint(left, right), f64::midpoint(top, bottom))
}

/// What two areas share, as a part of what they cover together.
fn overlap(a: Area, b: Area) -> f64 {
    let shared = size(Area(a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3)));
    shared / (size(a) + size(b) - shared)
}

fn around(a: Area, b: Area) -> Area {
    Area(a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

fn grown(Area(left, top, right, bottom): Area) -> Area {
    let (x, y) = ((right - left) * MARGIN, (bottom - top) * MARGIN);
    Area(
        (left - x).max(0.0),
        (top - y).max(0.0),
        (right + x).min(1.0),
        (bottom + y).min(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sight(score: f64, left: f64, top: f64, right: f64, bottom: f64) -> Sight {
        Sight {
            score,
            area: Area(left, top, right, bottom),
        }
    }

    fn reasons(found: &Found) -> Vec<Reason> {
        decide(found).unsure.iter().map(|unsure| unsure.reason).collect()
    }

    fn is_close(a: Area, b: Area) -> bool {
        [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)]
            .iter()
            .all(|(a, b)| (a - b).abs() < 1e-9)
    }

    #[test]
    fn a_clear_face_and_plate_are_covered_with_a_margin() {
        let found = Found {
            faces: vec![sight(0.8, 0.4, 0.2, 0.5, 0.4), sight(0.19, 0.1, 0.1, 0.2, 0.2)],
            plates: vec![sight(0.5, 0.7, 0.7, 0.8, 0.75), sight(0.07, 0.1, 0.1, 0.2, 0.2)],
            ..Found::default()
        };
        let decision = decide(&found);
        assert!(decision.unsure.is_empty());
        let [face, plate] = &decision.areas[..] else {
            panic!("{:?}", decision.areas)
        };
        assert!(face.shows == Shows::Face && is_close(face.edges, Area(0.39, 0.18, 0.51, 0.42)));
        assert!(plate.shows == Shows::Plate && is_close(plate.edges, Area(0.69, 0.695, 0.81, 0.755)));
    }

    #[test]
    fn a_plate_counts_if_either_model_finds_it() {
        let found = Found {
            plates: vec![sight(0.1, 0.1, 0.1, 0.2, 0.2), sight(0.1, 0.5, 0.5, 0.6, 0.6)],
            more_plates: vec![
                sight(0.9, 0.11, 0.1, 0.21, 0.2),
                sight(0.8, 0.8, 0.8, 0.9, 0.9),
                sight(0.6, 0.3, 0.3, 0.4, 0.4),
            ],
            ..Found::default()
        };
        let decision = decide(&found);
        assert_eq!(decision.areas.len(), 3);
        assert!(is_close(decision.areas[0].edges, grown(Area(0.1, 0.1, 0.21, 0.2))));
        // The second model is sure of the first one.
        assert_eq!(decision.unsure.len(), 1);
        assert!(is_close(decision.unsure[0].edges, grown(Area(0.5, 0.5, 0.6, 0.6))));
    }

    #[test]
    fn joining_uncovers_nothing_and_does_not_grow_from_one_face_to_the_next() {
        let faces: Vec<_> = (0..10)
            .map(|step| {
                let left = 0.03 * f64::from(step);
                sight(0.9 - left, left, 0.4, left + 0.1, 0.5)
            })
            .collect();
        let areas = joined(&faces, &FACE);
        assert!(areas.len() > 3);
        for face in &faces {
            let is_in = |known: &Sight| is_close(around(known.area, face.area), known.area);
            assert!(areas.iter().any(is_in));
        }
    }

    #[test]
    fn a_find_as_large_as_the_photo_is_not_covered_but_leaves_a_doubt() {
        let whole = sight(0.45, 0.0, 0.0, 1.0, 1.0);
        let found = Found {
            faces: vec![whole],
            plates: vec![whole],
            more_plates: vec![sight(0.8, 0.0, 0.0, 0.9, 1.0)],
            people: vec![whole],
            vehicles: vec![whole],
        };
        assert!(decide(&found).areas.is_empty());
        assert_eq!(
            reasons(&found),
            [
                Reason::PersonWithoutFace,
                Reason::VehicleWithoutPlate,
                Reason::TooLarge,
                Reason::TooLarge
            ]
        );
    }

    #[test]
    fn a_clear_face_that_fills_the_photo_is_covered() {
        let found = Found {
            faces: vec![sight(0.8, 0.0, 0.0, 1.0, 1.0)],
            ..Found::default()
        };
        let decision = decide(&found);
        assert!(is_close(decision.areas[0].edges, Area(0.0, 0.0, 1.0, 1.0)));
        assert_eq!(reasons(&found), [Reason::CutOffFace]);
    }

    #[test]
    fn each_reason_for_doubt() {
        let face = |sight| Found {
            faces: vec![sight],
            ..Found::default()
        };
        assert_eq!(reasons(&face(sight(0.29, 0.4, 0.4, 0.5, 0.5))), [Reason::LowScore]);
        assert_eq!(reasons(&face(sight(0.9, 0.0, 0.4, 0.1, 0.5))), [Reason::CutOffFace]);
        assert_eq!(reasons(&face(sight(0.9, 0.9, 0.9, 0.95, 1.0))), [Reason::CutOffFace]);
        assert_eq!(reasons(&face(sight(0.9, 0.4, 0.4, 0.41, 0.42))), [Reason::SmallFace]);

        let mut street = Found {
            people: vec![sight(0.6, 0.1, 0.1, 0.3, 0.9), sight(0.5, 0.11, 0.1, 0.3, 0.9)],
            vehicles: vec![sight(0.6, 0.5, 0.5, 0.9, 0.9)],
            ..Found::default()
        };
        assert_eq!(
            reasons(&street),
            [Reason::PersonWithoutFace, Reason::VehicleWithoutPlate]
        );
        street.faces.push(sight(0.9, 0.15, 0.12, 0.25, 0.25));
        street.more_plates.push(sight(0.9, 0.65, 0.8, 0.75, 0.85));
        assert_eq!(reasons(&street), []);
        // Too far away to show a face.
        street.people = vec![sight(0.6, 0.4, 0.4, 0.41, 0.45)];
        assert_eq!(reasons(&street), []);
    }

    #[test]
    fn missing_models_are_an_error() {
        let folder = tempfile::tempdir().unwrap();
        assert!(installed(folder.path()).is_err());
        fs::write(folder.path().join("models.json"), "[]").unwrap();
        assert!(installed(folder.path()).is_err());
        fs::write(
            folder.path().join("models.json"),
            include_bytes!("../models/models.json"),
        )
        .unwrap();
        assert_eq!(installed(folder.path()).unwrap().len(), 3);
    }
}
