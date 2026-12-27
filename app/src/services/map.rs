//! What the dataset page needs to draw a ready version on a map. It does not check access: ask only after the
//! policy has allowed it.

use std::time::Duration;

use geotrove_tiles::Shading;
use laravel::container::Inject;
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::models::{DatasetVersion, Kind, Meta};
use crate::services::large_files::LargeFiles;
use crate::services::tiles::Tiles;

/// How long the page waits to learn which colour controls fit a raster.
const SHADING_LIMIT: Duration = Duration::from_secs(5);

/// `None` if the version has no facts a map could use. The rest of the page still works then.
pub async fn of(tiles: &Tiles, files: Inject<LargeFiles>, version: &DatasetVersion, is_owner: bool) -> Option<Value> {
    let meta = Meta::of(version).map_err(laravel::report).ok()?;
    let extent = *meta.extent();

    let (kind, range, ramp, layers, complete_from) = match &meta {
        Meta::Raster(raster) => {
            // If the file cannot be opened now, the map offers no controls, and its tiles say what is wrong.
            // The page does not wait for slow storage. The opening goes on, for the tiles.
            let shading = match timeout(SHADING_LIMIT, tiles.shading(files, version)).await {
                Ok(shading) => shading.map_err(laravel::report).ok(),
                Err(_) => None,
            };
            let range = matches!(shading, Some(Shading::Ramp | Shading::Range))
                .then(|| json!({ "min": raster.min, "max": raster.max }));

            (Kind::Raster, range, shading == Some(Shading::Ramp), Vec::new(), None)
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
                        // What the file lacks is the owner's business.
                        "skipped": layer.skipped.filter(|_| is_owner),
                    })
                })
                .collect();

            (Kind::Vector, None, false, layers, vector.complete_from)
        }
    };

    Some(json!({
        "version_id": version.id,
        "kind": kind,
        "bounds": extent.bounds,
        "minzoom": extent.minzoom,
        "maxzoom": extent.maxzoom,
        "range": range,
        "ramp": ramp,
        "layers": layers,
        "complete_from": complete_from,
    }))
}
