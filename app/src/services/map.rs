//! What the dataset page needs to draw a ready version on a map. It does not check access: ask only after the
//! policy has allowed it.

use std::time::Duration;

use laravel::container::Inject;
use laravel::str::Str;
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::models::{DatasetVersion, Kind, Meta};
use crate::services::large_files::LargeFiles;
use crate::services::styles::{self, Fitted};
use crate::services::tiles::{Colouring, MapFile, Tiles};

/// How long the page waits to learn which colour controls fit a raster.
const SHADING_LIMIT: Duration = Duration::from_secs(5);
/// The most characters of a variable's title, which comes from the file.
const TITLE: usize = 200;

/// A version as the map draws it, and what the editor of its style needs to know.
pub struct Drawn {
    /// What the page is given.
    pub map: Value,
    /// Whether the style was saved for this version, and not taken over from an earlier one.
    pub own_style: bool,
    /// What the saved style names that this file does not have.
    pub dropped: Vec<String>,
    /// A raster's file could not be opened now, so which colours it takes is not known.
    pub unread: bool,
}

/// Which colour controls fit a raster, or `None` if its file cannot be opened now.
pub async fn colouring(tiles: &Tiles, files: Inject<LargeFiles>, version: &DatasetVersion) -> Option<Colouring> {
    // The page does not wait for slow storage. The opening goes on, for the tiles.
    let map = MapFile::first(version).map_err(laravel::report).ok()?;
    match timeout(SHADING_LIMIT, tiles.colouring(files, &map)).await {
        Ok(colouring) => colouring.map_err(laravel::report).ok(),
        Err(_) => None,
    }
}

/// `None` if the version has no facts a map could use. The rest of the page still works then.
pub async fn of(tiles: &Tiles, files: Inject<LargeFiles>, version: &DatasetVersion, can_edit: bool) -> Option<Drawn> {
    let meta = Meta::of(version).map_err(laravel::report).ok()?;
    // A table has no map.
    let extent = *meta.extent()?;

    let (kind, range, colouring, layers, complete_from) = match &meta {
        Meta::Raster(raster) => {
            // If the file cannot be opened now, the map offers no controls, and its tiles say what is wrong.
            let colouring = colouring(tiles, files, version).await;
            let range = colouring
                .is_some_and(|colouring| colouring.range)
                .then(|| json!({ "min": raster.min, "max": raster.max }));

            (Kind::Raster, range, colouring, Vec::new(), None)
        }
        Meta::Vector(vector) => {
            let layers = vector
                .layers
                .iter()
                .map(|layer| {
                    json!({
                        "name": layer.name,
                        "geometry": layer.geometry,
                        "too_small": layer.too_small,
                        // What the file lacks concerns only those who can correct it.
                        "skipped": layer.skipped.filter(|_| can_edit),
                        "fields": layer.fields.iter().map(|field| json!({
                            "name": field.name,
                            "type": field.kind,
                        })).collect::<Vec<_>>(),
                    })
                })
                .collect();

            (Kind::Vector, None, None, layers, vector.complete_from)
        }
        Meta::Table(_) => return None,
    };

    let unread = matches!(meta, Meta::Raster(_)) && colouring.is_none();
    let (Fitted { style, dropped }, own_style) = styles::fitted(version, &meta, colouring).await;

    // A file with several maps says what each variable is, and the page chooses one.
    let series = match &meta {
        Meta::Raster(raster) => raster.series.as_ref(),
        Meta::Vector(_) | Meta::Table(_) => None,
    };
    let takes_range = colouring.is_some_and(|colouring| colouring.range);
    let series = series.map(|series| {
        series
            .variables
            .iter()
            .map(|variable| {
                json!({
                    "name": variable.name,
                    "level": variable.level,
                    "title": variable.title.limit(TITLE),
                    "unit": variable.unit,
                    "range": takes_range.then(|| json!({ "min": variable.min, "max": variable.max })),
                    "times": variable.times,
                })
            })
            .collect::<Vec<_>>()
    });

    let map = json!({
        "series": series,
        "version_id": version.id,
        "kind": kind,
        "bounds": extent.bounds,
        "minzoom": extent.minzoom,
        "maxzoom": extent.maxzoom,
        "range": range,
        "ramp": colouring.is_some_and(|colouring| colouring.ramp),
        "classes": colouring.is_some_and(|colouring| colouring.classes),
        "layers": layers,
        "complete_from": complete_from,
        "style": style,
    });

    Some(Drawn {
        map,
        own_style,
        dropped,
        unread,
    })
}
