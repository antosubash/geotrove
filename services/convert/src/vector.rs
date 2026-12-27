//! Makes map tiles in one PMTiles file.

use std::f64::consts::PI;
use std::fs;
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::job::{Failure, Tools};
use crate::raster::CoordinateSystem;

pub const OUTPUT: &str = "vector.pmtiles";

const DAMAGED: &str = "This file is damaged or is not a GeoPackage";
const NOTHING_TO_SHOW: &str = "This file has nothing to show on a map";

/// Tippecanoe cannot guess a zoom level, for example from a single point.
const NO_GUESS: i32 = 110;

/// Tippecanoe could not make a tile small enough, however many shapes it left out.
const TILE_TOO_LARGE: i32 = 100;

/// How large a compressed tile may be, in bytes, if tiles of the usual 500 kB leave no way to show
/// all shapes. 60,000 shapes on top of each other take 1.4 MB.
const LARGEST_TILE: &str = "--maximum-tile-bytes=5000000";

/// Places are rounded to 600 metres there. A map with fewer levels would mislead.
const COARSEST: u32 = 4;

/// What `ogrinfo -json` says about a file.
#[derive(Deserialize)]
struct Info {
    #[serde(default)]
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    name: String,
    #[serde(default)]
    geometry_fields: Vec<GeometryField>,
    #[serde(default)]
    fields: Vec<Field>,
    #[serde(default)]
    feature_count: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeometryField {
    name: String,
    #[serde(rename = "type")]
    shape: String,
    extent: Option<[f64; 4]>,
    coordinate_system: Option<CoordinateSystem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Field {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    sub_type: Option<String>,
}

pub struct Plan {
    /// A guess, because nothing is known before the work is done.
    pub bytes: u64,
    layers: Vec<Layer>,
}

pub fn plan(tools: &Tools) -> Result<Plan, Failure> {
    let mut layers = info(tools, &["-if", "GPKG", "/source/source.gpkg"])?.layers;
    layers.retain(|layer| !layer.geometry_fields.is_empty() && layer.feature_count > 0);
    if layers.is_empty() {
        return Err(Failure::refused(NOTHING_TO_SHOW));
    }
    for layer in &layers {
        let system = &layer.geometry_fields[0].coordinate_system;
        if !system.as_ref().is_some_and(CoordinateSystem::is_on_earth) {
            return Err(Failure::refused("This file has no coordinate system"));
        }
        // SQL would not find a name in which GDAL's answer had to be repaired.
        let mut names = layer
            .fields
            .iter()
            .map(|field| &field.name)
            .chain([&layer.name, &layer.geometry_fields[0].name]);
        if names.any(|name| name.contains(char::REPLACEMENT_CHARACTER)) {
            return Err(Failure::refused(
                "This file has a layer or column name that is not valid text (UTF-8)",
            ));
        }
    }
    let source = fs::metadata(tools.source().join("source.gpkg"))?;
    Ok(Plan {
        bytes: source.len().saturating_mul(5),
        layers,
    })
}

#[derive(Serialize)]
pub struct Meta {
    layers: Vec<LayerMeta>,
    minzoom: u8,
    maxzoom: u8,
    /// Tiles from this zoom level on leave out no shape for lack of room. Nothing if even the last
    /// level does.
    complete_from: Option<u8>,
    bounds: [f64; 4],
}

#[derive(Serialize)]
struct LayerMeta {
    name: String,
    /// `point`, `line`, `polygon`, or `mixed` when the file does not promise one of them.
    geometry: &'static str,
    fields: Vec<FieldMeta>,
    /// How many lines and polygons, or parts of them, are smaller than the grid of the last zoom level, so that the map
    /// may not show them. Nothing if they could not be counted.
    too_small: Option<i64>,
    source: Source,
}

/// What the original says about itself, which the tiles no longer show.
#[derive(Serialize)]
struct Source {
    crs: String,
    /// Also those without a shape.
    rows: i64,
    columns: Vec<Column>,
}

#[derive(Serialize)]
struct Column {
    name: String,
    /// As GDAL names it, such as `Integer64`, `DateTime` or `Binary`.
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Serialize)]
struct FieldMeta {
    name: String,
    /// `number`, `boolean` or `string`, as in the tiles.
    #[serde(rename = "type")]
    kind: &'static str,
}

pub fn convert(tools: &Tools, plan: &Plan) -> Result<Meta, Failure> {
    let mut layers = Vec::new();
    let mut inputs = Vec::new();
    let mut copies = Vec::new();
    let mut shapes = 0;
    let mut bounds = [180.0_f64, 90.0, -180.0, -90.0];
    for (number, layer) in plan.layers.iter().enumerate() {
        let file = format!("layer-{number}.fgb");
        let Some(copied) = extract(tools, layer, &file)? else {
            continue;
        };
        let [west, south, east, north] = on_the_map(copied.extent)
            .ok_or_else(|| Failure::refused("This file has coordinates that are not on the Earth"))?;
        bounds = [
            bounds[0].min(west),
            bounds[1].min(south),
            bounds[2].max(east),
            bounds[3].max(north),
        ];
        shapes += copied.shapes;
        inputs.push(json!({"file": file, "layer": layer.name}).to_string());
        layers.push(LayerMeta {
            name: layer.name.clone(),
            geometry: geometry(&layer.geometry_fields[0].shape),
            source: layer.source(),
            fields: layer.shown_fields().map(Field::meta).collect(),
            too_small: None,
        });
        // SQL would take this column for the shape, which has no name in the copy.
        let hides_shape = layer
            .shown_fields()
            .any(|field| field.name.eq_ignore_ascii_case("geometry"));
        copies.push((!hides_shape).then_some((file, copied.name)));
    }
    if layers.is_empty() {
        return Err(Failure::refused(NOTHING_TO_SHOW));
    }

    let only_points = layers.iter().all(|layer| layer.geometry == "point");
    let least = least_zoom(bounds, only_points.then_some(shapes));
    if make_fitting_tiles(tools, least, &inputs)? != 0 {
        return Err(Failure::refused("This file could not be turned into map tiles"));
    }
    let Made {
        minzoom,
        maxzoom,
        complete_from,
    } = made(tools)?;
    for (layer, copy) in layers.iter_mut().zip(&copies) {
        if let Some((file, name)) = copy {
            layer.too_small = too_small(tools, file, name, maxzoom)?;
        }
    }
    Ok(Meta {
        layers,
        minzoom,
        maxzoom,
        complete_from,
        bounds,
    })
}

/// The part of the world map, from -180 to 180, on which tippecanoe draws an extent. Gives nothing
/// for coordinates that are no degrees.
fn on_the_map([west, south, east, north]: [f64; 4]) -> Option<[f64; 4]> {
    // Reprojection leaves the last digits uncertain.
    const ABOUT: f64 = 1e-6;
    if west < -360.0 - ABOUT || east > 360.0 + ABOUT || south < -90.0 - ABOUT || north > 90.0 + ABOUT {
        return None;
    }
    let turn = ((west + 180.0 + ABOUT) / 360.0).floor() * 360.0;
    let (west, east) = match (west - turn, east - turn) {
        (west, east) if east <= 180.0 + ABOUT => (west.max(-180.0), east.min(180.0)),
        // It crosses longitude 180, so it has a part at each end of the map.
        _ => (-180.0, 180.0),
    };
    Some([west, south.max(-90.0), east, north.min(90.0)])
}

/// The last zoom level must be at least this. Tippecanoe guesses it from the distance between
/// shapes, and rounds places to 1/4096 of a tile there: 10 km for a few shapes far apart. This
/// goes as deep as a moderate number of tiles allows, at most to a rounding of half a metre.
fn least_zoom([west, south, east, north]: [f64; 4], points: Option<i64>) -> u32 {
    const DEEPEST: u32 = 14;
    const TILES: f64 = 65_536.0;
    if points.is_some_and(|points| points as f64 * f64::from(DEEPEST) < TILES) {
        return DEEPEST;
    }
    // From 0 at the top of the web map to 1 at its end.
    let down = |latitude: f64| {
        let y = latitude.clamp(-85.05, 85.05).to_radians().tan().asinh();
        0.5 - y / (2.0 * PI)
    };
    let (width, height) = ((east - west) / 360.0, down(south) - down(north));
    let fits = |zoom: &u32| {
        let across = f64::from(*zoom).exp2();
        (width * across).ceil().max(1.0) * (height * across).ceil().max(1.0) <= TILES
    };
    (0..=DEEPEST).rev().find(fits).unwrap_or_default()
}

struct Copied {
    name: String,
    shapes: i64,
    extent: [f64; 4],
}

/// Copies one layer, in degrees, to a file that tippecanoe reads. Gives nothing if no row has a
/// shape.
fn extract(tools: &Tools, layer: &Layer, file: &str) -> Result<Option<Copied>, Failure> {
    let shape = quoted(&layer.geometry_fields[0].name);
    let mut columns = vec![shape.clone()];
    columns.extend(layer.shown_fields().map(|field| quoted(&field.name)));
    let sql = format!(
        "SELECT {} FROM {} WHERE {shape} IS NOT NULL AND NOT ST_IsEmpty({shape})",
        columns.join(", "),
        quoted(&layer.name)
    );
    let mut args = vec!["-if", "GPKG", "-f", "FlatGeobuf", "-t_srs", "EPSG:4326", "-dim", "XY"];
    // The first `-nlt` accepts layers that mix kinds of shapes, the second straightens curves.
    args.extend(["-nlt", "GEOMETRY", "-nlt", "CONVERT_TO_LINEAR", "-explodecollections"]);
    args.extend(["-lco", "SPATIAL_INDEX=NO", "-sql", &sql, file, "/source/source.gpkg"]);
    if tools.run("ogr2ogr", &args)?.code != 0 {
        return Err(Failure::refused(
            "This file is damaged or has shapes that cannot be placed on the map",
        ));
    }

    // Without rows, GDAL writes nothing at all.
    if fs::symlink_metadata(tools.work().join(file))?.len() == 0 {
        return Ok(None);
    }
    let copied = info(tools, &["-if", "FlatGeobuf", file])?.layers.pop();
    Ok(copied.filter(|layer| layer.feature_count > 0).and_then(|layer| {
        Some(Copied {
            name: layer.name,
            shapes: layer.feature_count,
            extent: layer.geometry_fields.first()?.extent?,
        })
    }))
}

/// Gives tippecanoe's exit code.
fn make_fitting_tiles(tools: &Tools, least: u32, inputs: &[String]) -> Result<i32, Failure> {
    let guess = format!("--smallest-maximum-zoom-guess={least}");
    let mut result = make_tiles(tools, &["-zg", &guess, "--extend-zooms-if-still-dropping"], inputs);
    if matches!(result, Ok(NO_GUESS)) {
        // The first run leaves an unfinished file behind.
        result = make_tiles(tools, &["-z14", "--force"], inputs);
    }
    // Large shapes on top of each other stay together in every tile, so more zoom levels do not
    // help, and they need more space each time. Larger tiles hold them all.
    let mut next = Some(least);
    while let (Err(Failure::TooLarge) | Ok(TILE_TOO_LARGE), Some(zoom)) = (&result, next) {
        tools.clear_all_but("layer-*.fgb")?;
        fs::create_dir(tools.work().join("tmp"))?;
        result = make_tiles(tools, &[&format!("-z{zoom}"), LARGEST_TILE], inputs);
        next = zoom.checked_sub(2).filter(|zoom| *zoom >= COARSEST);
    }
    result
}

fn make_tiles(tools: &Tools, options: &[&str], inputs: &[String]) -> Result<i32, Failure> {
    let mut args = vec!["--quiet", "--drop-densest-as-needed", "-t", "/work/tmp", "-o", OUTPUT];
    // Otherwise several small polygons become one square, also at the last zoom level.
    args.push("--no-tiny-polygon-reduction-at-maximum-zoom");
    args.extend(options);
    for input in inputs {
        args.extend(["-L", input]);
    }
    tools.run("tippecanoe", &args).map(|finished| finished.code)
}

#[derive(Debug, PartialEq)]
struct Made {
    minzoom: u8,
    maxzoom: u8,
    complete_from: Option<u8>,
}

/// What tippecanoe noted in its output.
#[derive(Deserialize)]
struct Notes {
    minzoom: String,
    maxzoom: String,
    /// JSON in a text. Missing if there is nothing to say about any zoom level.
    strategies: Option<String>,
}

/// How many shapes one zoom level lacks, summed over its tiles.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Dropped {
    dropped_by_rate: u64,
    dropped_as_needed: u64,
}

fn made(tools: &Tools) -> Result<Made, Failure> {
    #[derive(Deserialize)]
    struct Decoded {
        properties: Notes,
    }
    // There is no zoom level 30, so this gives the notes and no tile. `json` holds samples of all
    // values and can be long.
    let args = ["-Z30", "-z30", "--exclude-metadata-row=json", OUTPUT];
    let decoded = tools.run("tippecanoe-decode", &args)?.json::<Decoded>();
    let made = decoded.and_then(|decoded| decoded.properties.read());
    made.ok_or_else(|| io::Error::other("the output is not a readable PMTiles file").into())
}

impl Notes {
    fn read(&self) -> Option<Made> {
        let (minzoom, maxzoom) = (self.minzoom.parse().ok()?, self.maxzoom.parse().ok()?);
        let levels: Vec<Dropped> = match &self.strategies {
            Some(levels) => serde_json::from_str(levels).ok()?,
            None => Vec::new(),
        };
        let lacks_shapes = |zoom: &u8| {
            let level = levels.get(usize::from(*zoom));
            level.is_some_and(|level| level.dropped_by_rate + level.dropped_as_needed > 0)
        };
        let complete_from = match (minzoom..=maxzoom).rev().find(lacks_shapes) {
            Some(zoom) if zoom == maxzoom => None,
            Some(zoom) => Some(zoom + 1),
            None => Some(minzoom),
        };
        Some(Made {
            minzoom,
            maxzoom,
            complete_from,
        })
    }
}

/// Counts the lines and polygons of a copied layer that are smaller than the grid of the last zoom
/// level, 4096 steps to a tile. Tippecanoe leaves most of them out without a note.
fn too_small(tools: &Tools, file: &str, layer: &str, maxzoom: u8) -> Result<Option<i64>, Failure> {
    #[derive(Deserialize)]
    struct Counted {
        layers: [Counts; 1],
    }
    #[derive(Deserialize)]
    struct Counts {
        features: [Row; 1],
    }
    #[derive(Deserialize)]
    struct Row {
        properties: Count,
    }
    #[derive(Deserialize)]
    struct Count {
        shapes: i64,
    }
    let step = 360.0 / 4096.0 / f64::from(maxzoom).exp2();
    let sql = format!(
        "SELECT COUNT(*) AS shapes FROM {} WHERE GeometryType(geometry) NOT LIKE '%POINT%' \
         AND ST_MaxX(geometry) - ST_MinX(geometry) < {step} \
         AND ST_MaxY(geometry) - ST_MinY(geometry) < {step} * cos(radians(ST_MinY(geometry)))",
        quoted(layer)
    );
    let args = [
        "-json",
        "-features",
        "-if",
        "FlatGeobuf",
        "-dialect",
        "SQLite",
        "-sql",
        &sql,
        file,
    ];
    let counted = tools.run("ogrinfo", &args)?.json::<Counted>();
    Ok(counted.map(|counted| counted.layers[0].features[0].properties.shapes))
}

fn geometry(shape: &str) -> &'static str {
    let is = |names: &[&str]| names.iter().any(|name| shape.contains(name));
    // `CurvePolygon` is a polygon, so look for lines last.
    if is(&["Polygon", "Surface"]) {
        "polygon"
    } else if is(&["Point"]) {
        "point"
    } else if is(&["String", "Curve"]) {
        "line"
    } else {
        "mixed"
    }
}

/// A name as SQL takes it, whatever it holds.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl Layer {
    /// Tippecanoe stops at a column with binary data, such as photos.
    fn shown_fields(&self) -> impl Iterator<Item = &Field> {
        self.fields.iter().filter(|field| field.kind != "Binary")
    }

    fn source(&self) -> Source {
        let system = self.geometry_fields[0].coordinate_system.as_ref();
        Source {
            crs: system.map(CoordinateSystem::name).unwrap_or_default(),
            rows: self.feature_count,
            columns: self
                .fields
                .iter()
                .map(|field| Column {
                    name: field.name.clone(),
                    kind: field.sub_type.as_ref().unwrap_or(&field.kind).clone(),
                })
                .collect(),
        }
    }
}

impl Field {
    fn meta(&self) -> FieldMeta {
        let kind = match self.kind.as_str() {
            _ if self.sub_type.as_deref() == Some("Boolean") => "boolean",
            "Integer" | "Integer64" | "Real" => "number",
            _ => "string",
        };
        FieldMeta {
            name: self.name.clone(),
            kind,
        }
    }
}

fn info(tools: &Tools, args: &[&str]) -> Result<Info, Failure> {
    let finished = tools.run("ogrinfo", &[&["-json"], args].concat())?;
    if finished.code != 0 {
        return Err(Failure::refused(DAMAGED));
    }
    finished.json().ok_or_else(|| Failure::refused(DAMAGED))
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;
    use std::path::Path;
    use std::process::Command;

    use super::*;

    /// Many large shapes in one place, such as the ranges of species, each with 20 corners.
    fn stacked(folder: &Path, shapes: u32, width: f64) {
        let mut rows = String::from("WKT;name\n");
        for number in 0..shapes {
            let x = 8.0 + f64::from(number % 60) / 60.0 * width;
            let y = 46.0 + f64::from(number % 50) / 50.0 * width;
            let corner = |step: i32| {
                let angle = f64::from(step % 20) / 10.0 * PI;
                format!("{} {}", x + 4.0 * angle.cos(), y + 3.0 * angle.sin())
            };
            let corners = (0..=20).map(corner).collect::<Vec<_>>().join(",");
            writeln!(rows, "POLYGON (({corners}));number {number}").unwrap();
        }
        writeln!(rows, "\"LINESTRING (8 46,8.000001 46.000001)\";a metre long").unwrap();
        fs::write(folder.join("stacked.csv"), rows).unwrap();
        let made = Command::new("ogr2ogr")
            .current_dir(folder)
            .args(["source/source.gpkg", "stacked.csv", "-a_srs", "EPSG:4326"])
            .args(["-oo", "SEPARATOR=SEMICOLON", "-oo", "KEEP_GEOM_COLUMNS=NO"])
            .status();
        assert!(made.unwrap().success());
    }

    /// The names of all shapes in the tile at the last zoom level that holds longitude 8, latitude 46.
    fn shapes_in_last_tile(folder: &Path, zoom: u8) -> usize {
        let across = f64::from(zoom).exp2();
        let x = (188.0 / 360.0 * across) as u32;
        let y = ((0.5 - 46_f64.to_radians().tan().asinh() / (2.0 * PI)) * across) as u32;
        let decoded = Command::new("tippecanoe-decode")
            .arg(folder.join("work").join(OUTPUT))
            .args([zoom.to_string(), x.to_string(), y.to_string()])
            .output()
            .unwrap();
        let text = String::from_utf8(decoded.stdout).unwrap();
        (0..3000)
            .filter(|number| text.contains(&format!("\"number {number}\"")))
            .count()
    }

    #[test]
    fn shapes_on_top_of_each_other_are_all_on_the_map() {
        let folder = tempfile::tempdir().unwrap();
        let tools = Tools::for_test(folder.path(), 6_000_000);
        stacked(folder.path(), 3000, 1.0);

        let meta = plan(&tools).and_then(|plan| convert(&tools, &plan)).ok().unwrap();
        assert!((4..12).contains(&meta.maxzoom), "{}", meta.maxzoom);
        assert_eq!(meta.complete_from, Some(0));
        assert_eq!(meta.layers[0].too_small, Some(1));
        assert_eq!(shapes_in_last_tile(folder.path(), meta.maxzoom), 3000);
    }

    #[test]
    fn a_file_that_fits_no_zoom_level_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let tools = Tools::for_test(folder.path(), 1_600_000);
        stacked(folder.path(), 3000, 1.0);
        let result = plan(&tools).and_then(|plan| convert(&tools, &plan));
        assert!(matches!(result, Err(Failure::TooLarge)));
    }

    #[test]
    fn a_column_named_like_the_shape_gives_no_false_count() {
        let folder = tempfile::tempdir().unwrap();
        let tools = Tools::for_test(folder.path(), 100_000_000);
        stacked(folder.path(), 5, 1.0);
        let made = Command::new("ogrinfo")
            .arg(folder.path().join("source/source.gpkg"))
            .args(["-sql", "ALTER TABLE stacked RENAME COLUMN name TO Geometry"])
            .output();
        assert!(made.unwrap().status.success());
        let meta = plan(&tools).and_then(|plan| convert(&tools, &plan)).ok().unwrap();
        assert_eq!(meta.layers[0].fields[0].name, "Geometry");
        assert_eq!(meta.layers[0].too_small, None);
    }

    #[test]
    fn notes_tell_from_which_zoom_level_all_shapes_are_there() {
        let complete_from = |strategies: Option<&str>| {
            let notes = Notes {
                minzoom: "0".into(),
                maxzoom: "2".into(),
                strategies: strategies.map(str::to_owned),
            };
            notes.read().unwrap().complete_from
        };
        assert_eq!(complete_from(None), Some(0));
        assert_eq!(complete_from(Some(r#"[{},{"tiny_polygons":3},{}]"#)), Some(0));
        assert_eq!(
            complete_from(Some(r#"[{"dropped_by_rate":9},{"dropped_as_needed":3},{}]"#)),
            Some(2)
        );
        assert_eq!(complete_from(Some(r#"[{},{},{"dropped_as_needed":3}]"#)), None);
    }
}
