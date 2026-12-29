//! A vector file, ready for the map.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use app::models::{Dataset, DatasetVersion, Kind};
use app::services::large_files::LargeFiles;
use app::services::questions::PROGRAM;
use arrow_array::{ArrayRef, BinaryArray, Int64Array, RecordBatch, StringArray};
use geotrove_features::{Features, OnDisk, index_rows};
use laravel::model::update;
use laravel::testing::prelude::*;
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use serde_json::{Value, json};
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

/// The attribute table of the same cities, as the converter writes it.
fn city_table() -> (TempDir, PathBuf) {
    let out = Command::new("ogrinfo")
        .args(["-json", "-features", "../tests/data/europe.gpkg", "places"])
        .output()
        .expect("ogrinfo is needed for these tests");
    let answer: Value = serde_json::from_slice(&out.stdout).expect("the cities as JSON");
    let cities = answer["layers"][0]["features"].as_array().expect("a list");
    let of = |name: &'static str| cities.iter().map(move |city| &city["properties"][name]);
    // Each city as a WKB point: little-endian, type 1, then x and y.
    let points: Vec<Vec<u8>> = cities
        .iter()
        .map(|city| {
            let mut wkb = vec![1, 1, 0, 0, 0];
            for axis in 0..2 {
                let value = city["geometry"]["coordinates"][axis].as_f64().expect("a point");
                wkb.extend(value.to_le_bytes());
            }
            wkb
        })
        .collect();
    let columns: [(&str, ArrayRef); 4] = [
        ("name", Arc::new(of("name").map(Value::as_str).collect::<StringArray>())),
        (
            "country",
            Arc::new(of("adm0name").map(Value::as_str).collect::<StringArray>()),
        ),
        (
            "people",
            Arc::new(of("pop_max").map(Value::as_i64).collect::<Int64Array>()),
        ),
        ("geometry", Arc::new(BinaryArray::from_iter_values(&points))),
    ];
    let rows = RecordBatch::try_from_iter(columns).expect("columns of one length");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("table-0.parquet");
    let settings = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::default()))
        .set_key_value_metadata(Some(vec![KeyValue::new(
            "geo".to_owned(),
            json!({ "version": "1.1.0", "primary_column": "geometry", "columns": { "geometry": { "encoding": "WKB" } } })
                .to_string(),
        )]))
        .build();
    let mut writer = ArrowWriter::try_new(File::create(&path).unwrap(), rows.schema(), Some(settings)).unwrap();
    writer.write(&rows).unwrap();
    writer.close().unwrap();
    (dir, path)
}

/// A ready version of `dataset` with `file` as its map-ready copy.
pub async fn vector_version(app: &Application, dataset: &Dataset, file: &Path) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    let facts = json!({
        "layers": [{
            "name": "places", "geometry": "point", "fields": [],
            "source": {"crs": "EPSG:4326", "rows": 48, "columns": []},
        }],
        "tables": 1, "minzoom": 0, "maxzoom": ZOOM, "bounds": [-25.0, 34.0, 45.0, 72.0],
    });
    update!(version {
        kind: Kind::Vector,
        meta: facts,
    })
    .await?;
    store_derived(app, &version, file).await?;
    // Questions about the table run in the server's program, and this is a test.
    PROGRAM.get_or_init(|| env!("CARGO_BIN_EXE_geotrove-server").into());
    let (_folder, table) = city_table();
    app.resolve::<LargeFiles>()
        .await
        .store_file(&version.table_key(0), &table)
        .await?;

    Ok(version)
}

/// Adds what the converter writes so that the shapes can be searched by area.
pub async fn add_features(app: &Application, version: &mut DatasetVersion) -> laravel::Result<()> {
    store_features(app, version, &searchable_cities()?).await
}

/// The folder keeps the two files.
pub struct Searchable {
    _folder: TempDir,
    features: PathBuf,
    rows: PathBuf,
}

/// The two files of the cities, for whoever adds them to many versions: GDAL takes its time.
pub fn searchable_cities() -> laravel::Result<Searchable> {
    searchable(
        "../tests/data/europe.gpkg",
        "SELECT geom, ROWID + 0 AS c0, name AS c1, adm0name AS c2, pop_max AS c3 FROM places",
    )
}

/// The same for shapes of another file, picked by SQL with the columns of the cities.
pub async fn add_features_of(
    app: &Application,
    version: &mut DatasetVersion,
    source: &str,
    sql: &str,
) -> laravel::Result<()> {
    store_features(app, version, &searchable(source, sql)?).await
}

fn searchable(source: &str, sql: &str) -> laravel::Result<Searchable> {
    let folder = tempfile::tempdir().unwrap();
    let (features, rows) = (
        folder.path().join("features-0.fgb"),
        folder.path().join("features-0.rows"),
    );
    // As the converter does: the columns are named by their place, the number of the row first.
    #[rustfmt::skip]
    run("ogr2ogr", &[
        "-f", "FlatGeobuf", "-t_srs", "EPSG:4326", "-dim", "XY", "-nlt", "GEOMETRY",
        "--config", "OGR_GEOJSON_MAX_OBJ_SIZE", "0",
        "-unsetFid", "-dialect", "SQLite",
        "-sql", sql,
        features.to_str().unwrap(), source,
    ]);
    let mut shapes = Features::open(OnDisk::open(&features)?).unwrap();
    let list = File::options().read(true).write(true).create_new(true).open(&rows)?;
    let count = shapes.count();
    index_rows(&mut shapes, count, &list).unwrap();

    Ok(Searchable {
        _folder: folder,
        features,
        rows,
    })
}

pub async fn store_features(
    app: &Application,
    version: &mut DatasetVersion,
    searchable: &Searchable,
) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    files.store_file(&version.features_key(0), &searchable.features).await?;
    files
        .store_file(&version.features_rows_key(0), &searchable.rows)
        .await?;
    let mut facts = version.meta.clone().expect("the facts of a vector version");
    facts["features"] = 1.into();
    update!(version { meta: facts }).await?;

    Ok(())
}
