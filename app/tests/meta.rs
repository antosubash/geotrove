//! Reads what the converter writes. The examples follow the contract in the build plan.

mod support;

use app::models::meta::{FieldType, Geometry, PixelType};
use app::models::{DatasetVersion, Kind, Meta, Status};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::{dataset_of, user, version_of};

fn raster() -> Value {
    json!({
        "bands": 2, "dtype": "uint16", "nodata": null, "alpha": true, "min": 12.0, "max": 900.5,
        "minzoom": 3, "maxzoom": 9, "bounds": [10.0, 45.0, 16.0, 48.0],
        "source": {"crs": "EPSG:3035", "bands": 1, "width": 600, "height": 360, "pixel_size": [100.0, 100.0]},
    })
}

fn vector() -> Value {
    json!({
        "layers": [{
            "name": "roads:2020", "geometry": "line",
            "fields": [{"name": "lanes", "type": "number"}],
            "source": {
                "crs": "EPSG:4326", "rows": 12,
                "columns": [{"name": "lanes", "type": "Integer"}, {"name": "photo", "type": "Binary"}],
            },
            "too_small": 2,
        }],
        "minzoom": 0, "maxzoom": 14, "complete_from": 5, "bounds": [-180.0, -60.0, 180.0, 85.0],
    })
}

fn changed(mut value: Value, key: &str, to: Value) -> Value {
    value[key] = to;
    value
}

#[test]
fn a_raster_is_read() {
    let Ok(Meta::Raster(meta)) = Meta::read(Kind::Raster, &raster()) else {
        panic!("not a raster");
    };
    assert_eq!((meta.bands, meta.dtype, meta.alpha), (2, PixelType::UInt16, true));
    assert_eq!((meta.nodata, meta.min, meta.max), (None, 12.0, 900.5));
    assert_eq!((meta.extent.minzoom, meta.extent.maxzoom), (3, 9));
    assert_eq!(meta.extent.bounds, [10.0, 45.0, 16.0, 48.0]);
    assert_eq!((meta.source.width, meta.source.height), (600, 360));
}

#[test]
fn a_vector_file_is_read() {
    let Ok(Meta::Vector(meta)) = Meta::read(Kind::Vector, &vector()) else {
        panic!("not a vector file");
    };
    assert_eq!(meta.layers[0].name, "roads:2020");
    assert_eq!(meta.layers[0].geometry, Geometry::Line);
    assert_eq!(meta.layers[0].fields[0].kind, FieldType::Number);
    assert_eq!(meta.layers[0].source.columns[1].kind, "Binary");
    assert_eq!((meta.complete_from, meta.layers[0].too_small), (Some(5), Some(2)));
    // Versions that were converted earlier have no tables and no shapes to search.
    assert_eq!((meta.tables, meta.features), (0, 0));

    let Ok(Meta::Vector(meta)) = Meta::read(Kind::Vector, &changed(vector(), "complete_from", Value::Null)) else {
        panic!("not a vector file");
    };
    assert_eq!(meta.complete_from, None);
}

#[test]
fn a_no_data_value_may_be_a_text() {
    let nodata = |value| match Meta::read(Kind::Raster, &changed(raster(), "nodata", value)) {
        Ok(Meta::Raster(meta)) => meta.nodata,
        _ => panic!("not a raster"),
    };
    assert_eq!(nodata(json!(-9999)), Some(-9999.0));
    assert!(nodata(json!("NaN")).is_some_and(f64::is_nan));
    assert_eq!(nodata(json!("-inf")), Some(f64::NEG_INFINITY));
}

#[test]
fn keys_that_are_not_known_yet_are_accepted() {
    assert!(Meta::read(Kind::Raster, &changed(raster(), "statistics", json!([1, 2]))).is_ok());
}

#[test]
fn facts_that_no_map_can_use_are_refused() {
    for (key, value) in [
        ("bands", json!(0)),
        ("dtype", json!("complex64")),
        ("nodata", json!("many")),
        ("min", json!(901)),
        ("max", Value::Null),
        ("minzoom", json!(10)),
        ("maxzoom", json!(25)),
        ("bounds", json!([10, 45, 190, 48])),
        ("bounds", json!([16, 45, 10, 48])),
        ("bounds", json!([10, 45, 16])),
        ("source", Value::Null),
    ] {
        let value = changed(raster(), key, value);
        assert!(Meta::read(Kind::Raster, &value).is_err(), "{key}: {}", value[key]);
    }
    assert!(Meta::read(Kind::Vector, &changed(vector(), "layers", json!([]))).is_err());
    assert!(Meta::read(Kind::Vector, &raster()).is_err());
}

#[laravel::test]
async fn the_largest_numbers_survive_the_database(_app: Application) -> laravel::Result<()> {
    let mut version = version_of(&dataset_of(&user().await?).await?).await?;
    // Some programs mark pixels without data like this. PostgreSQL writes it with all its 309 digits.
    let meta = changed(raster(), "nodata", json!(f64::MIN));
    update!(version { meta: Some(meta) }).await?;

    let mut version = DatasetVersion::find_or_fail(version.id).await?;
    let Meta::Raster(meta) = Meta::of(&version)? else {
        panic!("not a raster");
    };
    assert_eq!(meta.nodata, Some(f64::MIN));

    update!(version { status: Status::Failed }).await?;
    assert!(Meta::of(&version).is_err());

    Ok(())
}

#[test]
fn rows_left_out_of_a_table_are_counted() {
    let mut table = vector();
    let skipped = |value: &Value| {
        let Ok(Meta::Vector(meta)) = Meta::read(Kind::Vector, value) else {
            panic!("not a vector file");
        };
        meta.layers[0].skipped
    };
    assert_eq!(skipped(&table), None);
    table["layers"][0]["skipped"] = json!(3);
    assert_eq!(skipped(&table), Some(3));
}
