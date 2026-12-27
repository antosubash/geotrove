//! What the dataset page needs to draw a ready version on a map. It does not check access: ask only after the
//! policy has allowed it.

use geotrove_tiles::Shading;
use laravel::container::Inject;
use serde_json::{Value, json};

use crate::models::{DatasetVersion, Kind, Meta};
use crate::services::large_files::LargeFiles;
use crate::services::tiles::Tiles;

/// `None` if the version has no facts a map could use. The rest of the page still works then.
pub async fn of(tiles: &Tiles, files: Inject<LargeFiles>, version: &DatasetVersion) -> Option<Value> {
    let meta = Meta::of(version).map_err(laravel::report).ok()?;
    let extent = *meta.extent();

    let (kind, range, ramp, layers) = match &meta {
        Meta::Raster(raster) => {
            // If the file cannot be opened now, the map offers no controls, and its tiles say what is wrong.
            let shading = tiles.shading(files, version).await.map_err(laravel::report).ok();
            let range = matches!(shading, Some(Shading::Ramp | Shading::Range))
                .then(|| json!({ "min": raster.min, "max": raster.max }));

            (Kind::Raster, range, shading == Some(Shading::Ramp), Vec::new())
        }
        Meta::Vector(vector) => {
            let layers = vector
                .layers
                .iter()
                .map(|layer| json!({ "name": layer.name, "geometry": layer.geometry }))
                .collect();

            (Kind::Vector, None, false, layers)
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
    }))
}
