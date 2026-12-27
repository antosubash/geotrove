//! A vector file, ready for the map.

use std::path::{Path, PathBuf};

use app::models::{Dataset, DatasetVersion, Kind};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;
use tempfile::TempDir;

use super::{run, store_derived, version_of};

/// The deepest zoom of the map-ready copy, and Vienna on it.
pub const ZOOM: u8 = 8;
pub const VIENNA: (f64, f64) = (16.3647, 48.2020);

/// `europe.gpkg`'s cities as the converter turns them into vector tiles.
pub fn cities() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let fgb = dir.path().join("places.fgb");
    let target = dir.path().join("vector.pmtiles");
    let text = |path: &Path| path.to_str().unwrap().to_owned();
    #[rustfmt::skip]
    run("ogr2ogr", &[
        "-if", "GPKG", "-f", "FlatGeobuf", "-t_srs", "EPSG:4326", "-lco", "SPATIAL_INDEX=NO",
        &text(&fgb), "../tests/data/europe.gpkg", "places",
    ]);
    #[rustfmt::skip]
    run("tippecanoe", &[
        "-q", "-z8", "-r1", "-t", &text(dir.path()), "-o", &text(&target), "-l", "places", &text(&fgb),
    ]);
    (dir, target)
}

/// A ready version of `dataset` with `file` as its map-ready copy.
pub async fn vector_version(app: &Application, dataset: &Dataset, file: &Path) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    let facts = json!({
        "layers": [{
            "name": "places", "geometry": "point", "fields": [],
            "source": {"crs": "EPSG:3035", "rows": 48, "columns": []},
        }],
        "minzoom": 0, "maxzoom": ZOOM, "bounds": [-25.0, 34.0, 45.0, 72.0],
    });
    update!(version {
        kind: Kind::Vector,
        meta: facts,
    })
    .await?;
    store_derived(app, &version, file).await?;

    Ok(version)
}
