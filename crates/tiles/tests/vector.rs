use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use geotrove_tiles::{Archive, VectorError, vector_tile};
use object_store::local::LocalFileSystem;
use tempfile::TempDir;

fn run(program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("{program} is needed for these tests: {error}"));
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// `europe.gpkg` as the converter turns it into vector tiles (see the build plan, Task 4).
fn europe() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/europe.gpkg");
    let mut layers = Vec::new();
    for name in ["countries", "places"] {
        let fgb = dir.path().join(format!("{name}.fgb"));
        #[rustfmt::skip]
        run("ogr2ogr", &[
            "-if", "GPKG", "-f", "FlatGeobuf", "-t_srs", "EPSG:4326", "-nlt", "GEOMETRY",
            "-explodecollections", "-lco", "SPATIAL_INDEX=NO", path(&fgb), path(&source), name,
        ]);
        layers.push(format!(r#"{{"file":"{}","layer":"{name}"}}"#, path(&fgb)));
    }
    let target = dir.path().join("vector.pmtiles");
    #[rustfmt::skip]
    run("tippecanoe", &[
        "-q", "-z8", "--drop-densest-as-needed", "-t", path(dir.path()), "-o", path(&target),
        "-L", &layers[0], "-L", &layers[1],
    ]);
    (dir, target)
}

async fn open(file: &Path) -> Result<Archive, VectorError> {
    let store = Arc::new(LocalFileSystem::new_with_prefix(file.parent().unwrap()).unwrap());
    Archive::open(store, file.file_name().unwrap().to_str().unwrap().into()).await
}

/// The map tile that holds a point.
fn tile_at(z: u8, longitude: f64, latitude: f64) -> (u32, u32) {
    let size = f64::from(1u32 << z);
    let x = (longitude + 180.0) / 360.0 * size;
    let y = (1.0 - latitude.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * size;
    (x as u32, y as u32)
}

/// What GDAL finds in a tile. It learns where the tile lies from the names of its folders.
fn describe(tile: &[u8], z: u8, x: u32, y: u32) -> String {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(format!("{z}/{x}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{y}.pbf"));
    std::fs::File::create(&file).unwrap().write_all(tile).unwrap();
    run("ogrinfo", &["-al", path(&file)])
}

#[tokio::test]
async fn a_tile_holds_both_layers_where_the_map_expects_them() {
    let (_dir, file) = europe();
    let archive = open(&file).await.unwrap();
    // Vienna.
    let (x, y) = tile_at(8, 16.3647, 48.2020);

    let tile = vector_tile(&archive, 8, x, y).await.unwrap().expect("a tile");

    assert_eq!(archive.content_encoding(), Some("gzip"));
    assert_eq!(tile[..2], [0x1f, 0x8b], "sent on as stored, still compressed");
    let found = describe(&tile, 8, x, y);
    assert!(found.contains("Layer name: countries"), "{found}");
    assert!(found.contains("Layer name: places"), "{found}");
    assert!(found.contains("name (String) = Vienna"), "{found}");
}

#[tokio::test]
async fn a_tile_with_nothing_in_it_is_empty() {
    let (_dir, file) = europe();
    let archive = open(&file).await.unwrap();
    let (x, y) = tile_at(8, -150.0, -40.0);

    assert!(vector_tile(&archive, 8, x, y).await.unwrap().is_none());
    // Vienna, but deeper than the archive goes.
    let (x, y) = tile_at(9, 16.3647, 48.2020);
    assert!(vector_tile(&archive, 9, x, y).await.unwrap().is_none());
    // Tiles that cannot exist.
    for (z, x, y) in [(0, 1, 0), (3, 0, 8), (32, 0, 0), (255, 0, 0)] {
        assert!(vector_tile(&archive, z, x, y).await.unwrap().is_none(), "{z}/{x}/{y}");
    }
}

#[tokio::test]
async fn a_large_archive_lists_tiles_in_further_directories() {
    let dir = tempfile::tempdir().unwrap();
    let points = dir.path().join("points.geojson");
    // Enough tiles that their list does not fit in the start of the file.
    let mut lines = String::new();
    for i in 0..30_000u32 {
        let longitude = f64::from(i % 200) * 1.7 - 170.0;
        let latitude = f64::from(i / 200) * 0.9 - 67.0;
        lines.push_str(&format!(
            r#"{{"type":"Feature","properties":{{"n":{i}}},"geometry":{{"type":"Point","coordinates":[{longitude},{latitude}]}}}}"#
        ));
        lines.push('\n');
    }
    std::fs::write(&points, lines).unwrap();
    let file = dir.path().join("vector.pmtiles");
    #[rustfmt::skip]
    run("tippecanoe", &["-q", "-z10", "-r1", "-t", path(dir.path()), "-o", path(&file), "-l", "points", path(&points)]);
    let header = std::fs::read(&file).unwrap();
    let leaf_length = u64::from_le_bytes(header[48..56].try_into().unwrap());
    assert!(leaf_length > 0, "the test needs further directories");
    let archive = open(&file).await.unwrap();

    let last = 29_999u32;
    let (longitude, latitude) = (f64::from(last % 200) * 1.7 - 170.0, f64::from(last / 200) * 0.9 - 67.0);
    let (x, y) = tile_at(10, longitude, latitude);
    let tile = vector_tile(&archive, 10, x, y).await.unwrap().expect("a tile");

    assert!(describe(&tile, 10, x, y).contains("n (Integer) = 29999"));
}

#[tokio::test]
async fn only_a_vector_tile_archive_opens() {
    let (dir, file) = europe();
    // The same archive, saying that it holds PNG pictures.
    let mut bytes = std::fs::read(&file).unwrap();
    bytes[99] = 2;
    std::fs::write(dir.path().join("pictures.pmtiles"), bytes).unwrap();
    std::fs::write(dir.path().join("text.pmtiles"), "not an archive at all".repeat(100)).unwrap();

    let pictures = open(&dir.path().join("pictures.pmtiles")).await;
    assert!(matches!(pictures, Err(VectorError::NotVector)));
    for name in ["text.pmtiles", "missing.pmtiles"] {
        assert!(open(&dir.path().join(name)).await.is_err(), "{name}");
    }
}
