//! Covers areas of photos, such as faces and number plates.

use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::images::{Expected, check_folders, read_one};
use crate::job::{Failure, Tools};
use crate::reader::COVER_PHOTO;
use crate::reader::photos::{Area, FOLDER};

/// Far more than a photo of a crowd needs. They go to the sandbox as one argument, whose length is limited.
const MOST_AREAS: usize = 1000;

/// What to do with the photo `source/{number}.jpg`, where the number is its place in the list.
#[derive(Deserialize)]
pub struct Order {
    /// Required, so that a photo never counts as covered because a mistake left it out.
    areas: Vec<Area>,
}

#[derive(Serialize)]
pub struct Meta {
    /// As many as in the order, and in the same sequence.
    photos: Vec<Photo>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Photo {
    /// The folder in `work/` with the copies.
    Covered {
        folder: String,
    },
    Failed {
        reason: String,
    },
}

/// Guesses how many bytes the copies take, twice of which is set aside. As for clean copies.
pub fn plan(tools: &Tools, orders: &[Order]) -> Result<u64, Failure> {
    // The worker made this list, so a mistake in it says nothing about the photos.
    let is_usable = |order: &Order| order.areas.len() <= MOST_AREAS && order.areas.iter().all(|area| area.is_inside());
    if orders.is_empty() || !orders.iter().all(is_usable) {
        return Err(io::Error::other("the order names no photos, or areas that cannot be covered").into());
    }
    let mut bytes = 0_u64;
    for number in 0..orders.len() {
        bytes = bytes.saturating_add(fs::metadata(tools.source().join(format!("{number}.jpg")))?.len());
    }
    Ok(bytes.saturating_mul(3))
}

pub fn convert(tools: &Tools, orders: &[Order]) -> Result<Meta, Failure> {
    fs::create_dir(tools.work().join(FOLDER))?;
    let mut photos = Vec::new();
    for (number, order) in orders.iter().enumerate() {
        // The reader makes the folder, because an earlier sandbox could have put a link in the place of `photos`.
        let folder = format!("{FOLDER}/{number}");
        let areas = serde_json::to_string(&order.areas).map_err(io::Error::from)?;
        let photo = format!("/source/{number}.jpg");
        photos.push(match read_one(tools, &[COVER_PHOTO, &photo, &areas, &folder])? {
            Ok(()) => Photo::Covered { folder },
            Err(reason) => Photo::Failed { reason },
        });
    }
    let covered = photos.iter().filter_map(|photo| match photo {
        Photo::Covered { folder } => Some(Expected {
            folder,
            has_original: false,
            has_copies: true,
        }),
        Photo::Failed { .. } => None,
    });
    check_folders(tools, covered)?;
    Ok(Meta { photos })
}
