//! Covers areas of photos, such as faces and number plates.

use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::find::{self, Decision};
use crate::images::{Expected, check_folders, read_one};
use crate::job::{Failure, Tools};
use crate::reader::COVER_PHOTO;
use crate::reader::photos::{Area, FOLDER};

/// Far more than a photo of a crowd needs. They go to the sandbox as one argument, whose length is limited.
const MOST_AREAS: usize = 1000;

/// What to do with the photo `source/{number}.jpg`, where the number is its place in the list.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    /// Required, so that a photo never counts as covered because a mistake left it out.
    areas: Vec<Area>,
    /// Whether to look for faces and number plates too, and to cover them.
    #[serde(default)]
    find: bool,
}

#[derive(Serialize)]
pub struct Meta {
    /// Those that looked for faces and plates, if the order asks for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    models: Option<Vec<find::Model>>,
    /// As many as in the order, and in the same sequence.
    photos: Vec<Photo>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Photo {
    /// The folder in `work/` with the copies.
    Covered {
        folder: String,
        #[serde(flatten)]
        found: Option<Decision>,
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
    let models = orders.iter().any(|order| order.find).then(find::models).transpose()?;
    fs::create_dir(tools.work().join(FOLDER))?;
    let mut photos = Vec::new();
    for (number, order) in orders.iter().enumerate() {
        // The reader makes the folder, because an earlier sandbox could have put a link in the place of `photos`.
        let folder = format!("{FOLDER}/{number}");
        let photo = format!("/source/{number}.jpg");
        photos.push(match cover(tools, order, &photo, &folder)? {
            Ok(found) => Photo::Covered { folder, found },
            Err(reason) => Photo::Failed { reason },
        });
    }
    let covered = photos.iter().filter_map(|photo| match photo {
        Photo::Covered { folder, .. } => Some(Expected {
            folder,
            has_original: false,
            has_copies: true,
        }),
        Photo::Failed { .. } => None,
    });
    check_folders(tools, covered)?;
    Ok(Meta { models, photos })
}

/// Writes the copies of one photo, and says what was found in it. The inner error says why it cannot be used.
fn cover(tools: &Tools, order: &Order, photo: &str, folder: &str) -> Result<Result<Option<Decision>, String>, Failure> {
    let found = match order.find.then(|| find::find(tools, photo)).transpose()? {
        Some(Ok(found)) => Some(found),
        Some(Err(reason)) => return Ok(Err(reason)),
        None => None,
    };
    let mut areas = order.areas.clone();
    areas.extend(found.iter().flat_map(|found| found.areas.iter().map(|area| area.edges)));
    if areas.len() > MOST_AREAS {
        return Ok(Err(
            "This photo shows more faces and number plates than can be covered".to_owned()
        ));
    }
    let areas = serde_json::to_string(&areas).map_err(io::Error::from)?;
    Ok(read_one(tools, &[COVER_PHOTO, photo, &areas, folder])?.map(|()| found))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_with_a_misspelled_name_is_refused() {
        assert!(serde_json::from_str::<Order>(r#"{"areas": [], "find": true}"#).is_ok());
        assert!(serde_json::from_str::<Order>(r#"{"areas": [], "fnd": true}"#).is_err());
    }
}
