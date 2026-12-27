//! A raster file, ready for the map.

use std::path::{Path, PathBuf};

use app::models::{Dataset, DatasetVersion};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;
use tempfile::TempDir;

use super::{run, store_derived, version_with};

/// A place inside `elevation-float32.tif`, at the deepest zoom of its map-ready copy.
pub const ZOOM: u8 = 11;
pub const LONGITUDE: f64 = 15.6;
pub const LATITUDE: f64 = 48.4;
/// The file that the map-ready copy comes from.
const ORIGINAL: &str = "../tests/data/elevation-float32.tif";
/// The range that the version's facts give.
pub const MIN: f64 = 150.0;
pub const MAX: f64 = 1000.0;

/// `elevation-float32.tif` as the converter turns it into raster tiles.
pub fn elevation() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("raster.tif");
    #[rustfmt::skip]
    run("gdal_translate", &[
        "-q", "-if", "GTiff", "-of", "COG", "-co", "TILING_SCHEME=GoogleMapsCompatible",
        "-co", "COMPRESS=ZSTD", "-co", "PREDICTOR=YES", "-co", "BIGTIFF=YES", "-co", "RESAMPLING=NEAREST",
        "-co", "OVERVIEWS=IGNORE_EXISTING", "-co", "ADD_ALPHA=NO", "-a_nodata", "nan",
        ORIGINAL, target.to_str().unwrap(),
    ]);
    (dir, target)
}

/// A ready version of `dataset` with its original, and `file` as its map-ready copy.
pub async fn raster_version(app: &Application, dataset: &Dataset, file: &Path) -> laravel::Result<DatasetVersion> {
    let mut version = version_with(app, dataset, "elevation.tif", Path::new(ORIGINAL)).await?;
    let facts = json!({
        "bands": 1, "dtype": "float32", "nodata": "NaN", "alpha": false,
        "min": MIN, "max": MAX, "minzoom": 9, "maxzoom": ZOOM, "bounds": [15.29, 48.22, 15.99, 48.69],
        "source": {"crs": "EPSG:4326", "bands": 1, "width": 600, "height": 360, "pixel_size": [0.00083, 0.00083]},
    });
    update!(version { meta: facts }).await?;
    store_derived(app, &version, file).await?;

    Ok(version)
}
