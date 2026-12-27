//! Makes map tiles in one PMTiles file.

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
    let mut bounds = [180.0_f64, 90.0, -180.0, -90.0];
    for (number, layer) in plan.layers.iter().enumerate() {
        let file = format!("layer-{number}.fgb");
        let Some([west, south, east, north]) = extract(tools, layer, &file)? else {
            continue;
        };
        bounds = [
            bounds[0].min(west.max(-180.0)),
            bounds[1].min(south.max(-90.0)),
            bounds[2].max(east.min(180.0)),
            bounds[3].max(north.min(90.0)),
        ];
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

    let mut code = make_tiles(tools, &["-zg", "--extend-zooms-if-still-dropping"], &inputs)?;
    if code == NO_GUESS {
        // The first run leaves an unfinished file behind.
        code = make_tiles(tools, &["-z14", "--force"], &inputs)?;
    }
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

/// Copies one layer, in degrees, to a file that tippecanoe reads. Gives its extent, or nothing if
/// no row has a shape.
fn extract(tools: &Tools, layer: &Layer, file: &str) -> Result<Option<[f64; 4]>, Failure> {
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
    let copied = copied.filter(|layer| layer.feature_count > 0);
    Ok(copied.and_then(|layer| layer.geometry_fields.first()?.extent))
}

fn make_tiles(tools: &Tools, zoom: &[&str], inputs: &[String]) -> Result<i32, Failure> {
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
    serde_json::from_slice(&finished.output).map_err(|error| Failure::Broken(error.into()))
}
