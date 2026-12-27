//! Makes map tiles in one PMTiles file.

use std::f64::consts::PI;
use std::fs::{self, File};
use std::io::{self, Read};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::job::{Failure, Tools};
use crate::raster::CoordinateSystem;

pub const OUTPUT: &str = "vector.pmtiles";

const DAMAGED: &str = "This file is damaged or is not a GeoPackage";
const NOTHING_TO_SHOW: &str = "This file has nothing to show on a map";

/// Tippecanoe cannot guess a zoom level, for example from a single point.
const NO_GUESS: i32 = 110;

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
    bounds: [f64; 4],
}

#[derive(Serialize)]
struct LayerMeta {
    name: String,
    /// `point`, `line`, `polygon`, or `mixed` when the file does not promise one of them.
    geometry: &'static str,
    fields: Vec<FieldMeta>,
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
        });
    }
    if layers.is_empty() {
        return Err(Failure::refused(NOTHING_TO_SHOW));
    }

    let only_points = layers.iter().all(|layer| layer.geometry == "point");
    let mut least = least_zoom(bounds, only_points.then_some(shapes));
    let code = loop {
        match guess_and_make_tiles(tools, least, &inputs) {
            // Shapes that lie on top of each other fill tiles beyond what their number suggests.
            Err(Failure::TooLarge) if least > 0 => least = least.saturating_sub(2),
            code => break code?,
        }
        tools.empty_temporary_folder()?;
    };
    if code != 0 {
        return Err(Failure::refused("This file could not be turned into map tiles"));
    }
    let (minzoom, maxzoom) = zooms(tools)?;
    Ok(Meta {
        layers,
        minzoom,
        maxzoom,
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
            shapes: layer.feature_count,
            extent: layer.geometry_fields.first()?.extent?,
        })
    }))
}

fn guess_and_make_tiles(tools: &Tools, least: u32, inputs: &[String]) -> Result<i32, Failure> {
    let least = format!("--smallest-maximum-zoom-guess={least}");
    let code = make_tiles(tools, &["-zg", &least, "--extend-zooms-if-still-dropping"], inputs)?;
    if code == NO_GUESS {
        return make_tiles(tools, &["-z14"], inputs);
    }
    Ok(code)
}

fn make_tiles(tools: &Tools, zoom: &[&str], inputs: &[String]) -> Result<i32, Failure> {
    // An earlier run may have left an unfinished file.
    match fs::remove_file(tools.work().join(OUTPUT)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let mut args = vec!["--quiet", "--drop-densest-as-needed", "-t", "/work/tmp", "-o", OUTPUT];
    args.extend(zoom);
    for input in inputs {
        args.extend(["-L", input]);
    }
    tools.run("tippecanoe", &args).map(|finished| finished.code)
}

/// The smallest and largest zoom level, from the start of a PMTiles file.
fn zooms(tools: &Tools) -> io::Result<(u8, u8)> {
    let path = tools.work().join(OUTPUT);
    if !fs::symlink_metadata(&path)?.is_file() {
        return Err(io::Error::other("the output is not a plain file"));
    }
    let mut header = [0; 102];
    File::open(path)?.read_exact(&mut header)?;
    if !header.starts_with(b"PMTiles\x03") {
        return Err(io::Error::other("the output is not a PMTiles file"));
    }
    Ok((header[100], header[101]))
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
    use std::process::Command;

    use super::*;

    #[test]
    fn shapes_on_top_of_each_other_get_fewer_zoom_levels() {
        let folder = tempfile::tempdir().unwrap();
        let tools = Tools::for_test(folder.path(), 6_000_000);
        // Such as the ranges of species.
        let mut circles = String::from("WKT;name\n");
        for number in 0..3000 {
            let (x, y) = (
                8.0 + f64::from(number % 60) / 15.0,
                46.0 + f64::from(number % 50) / 15.0,
            );
            let corner = |step: i32| {
                let angle = f64::from(step % 20) / 10.0 * PI;
                format!("{} {}", x + 4.0 * angle.cos(), y + 3.0 * angle.sin())
            };
            let corners = (0..=20).map(corner).collect::<Vec<_>>().join(",");
            writeln!(circles, "POLYGON (({corners}));number {number}").unwrap();
        }
        fs::write(folder.path().join("circles.csv"), circles).unwrap();
        let made = Command::new("ogr2ogr")
            .current_dir(folder.path())
            .args(["source/source.gpkg", "circles.csv", "-a_srs", "EPSG:4326"])
            .args(["-oo", "SEPARATOR=SEMICOLON", "-oo", "KEEP_GEOM_COLUMNS=NO"])
            .status();
        assert!(made.unwrap().success());

        let meta = plan(&tools).and_then(|plan| convert(&tools, &plan)).ok().unwrap();
        assert!((4..12).contains(&meta.maxzoom), "{}", meta.maxzoom);
    }
}
