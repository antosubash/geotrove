//! Makes map tiles in one PMTiles file.

use std::f64::consts::PI;
use std::fs::{self, File};
use std::io::{self, Read};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::formats::{self, Format};
use crate::job::{Failure, Tools};
use crate::raster::CoordinateSystem;
use crate::reader::{self, Table};

pub const OUTPUT: &str = "vector.pmtiles";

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
    format: Format,
    /// Empty for a table, which is read only once there is room for it.
    inputs: Vec<Input>,
}

/// One layer of the map, and where GDAL finds it.
pub struct Input {
    /// The name of the layer on the map.
    pub name: String,
    /// The file, as the sandbox sees it.
    path: String,
    layer: Layer,
    /// Settings that GDAL needs to find the file.
    config: &'static [&'static str],
    /// The system of the file, where GDAL cannot find it out itself.
    system: Option<String>,
    /// What the original says, where the file that GDAL reads no longer does.
    source: Option<Source>,
    skipped: Option<i64>,
}

impl Input {
    /// The table that was made from a CSV or GeoParquet file.
    pub fn table(table: Table) -> Self {
        let fields = table
            .columns
            .iter()
            .map(|(name, kind)| {
                let (kind, sub_type) = match kind.strip_suffix("(Boolean)") {
                    Some(kind) => (kind.to_owned(), Some("Boolean".to_owned())),
                    None => (kind.clone(), None),
                };
                Field {
                    name: name.clone(),
                    kind,
                    sub_type,
                }
            })
            .collect();
        let layer = Layer {
            name: "source".to_owned(),
            geometry_fields: vec![GeometryField {
                name: String::new(),
                shape: table.shape,
                extent: None,
                coordinate_system: None,
            }],
            fields,
            feature_count: table.rows,
        };
        Self {
            name: layer.name.clone(),
            path: reader::TABLE.to_owned(),
            source: Some(Source {
                crs: table.crs,
                ..layer.source()
            }),
            layer,
            config: &[],
            system: Some(table.system),
            skipped: table.skipped,
        }
    }
}

pub fn plan(tools: &Tools, format: Format) -> Result<Plan, Failure> {
    let found = formats::find(tools, format)?;
    if found.inputs.is_empty() && !format.is_table() {
        return Err(Failure::refused(NOTHING_TO_SHOW));
    }
    Ok(Plan {
        bytes: found.bytes,
        format,
        inputs: found.inputs,
    })
}

/// The layers with shapes in a file that GDAL reads as it is.
pub fn inputs(
    tools: &Tools,
    format: Format,
    path: &str,
    config: &'static [&'static str],
) -> Result<Vec<Input>, Failure> {
    let mut layers = info(tools, format, path, config)?.layers;
    layers.retain(|layer| !layer.geometry_fields.is_empty() && layer.feature_count > 0);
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
    let input = |layer: Layer| Input {
        name: layer.name.clone(),
        path: path.to_owned(),
        layer,
        config,
        system: None,
        source: None,
        skipped: None,
    };
    Ok(layers.into_iter().map(input).collect())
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
    /// Rows of a CSV file without usable coordinates.
    #[serde(skip_serializing_if = "Option::is_none")]
    skipped: Option<i64>,
}

/// What the original says about itself, which the tiles no longer show.
#[derive(Clone, Serialize)]
struct Source {
    crs: String,
    /// Also those without a shape.
    rows: i64,
    columns: Vec<Column>,
}

#[derive(Clone, Serialize)]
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
    let read;
    let found = if plan.format.is_table() {
        read = formats::read_table(tools, plan.format)?;
        &read
    } else {
        &plan.inputs
    };
    let mut layers = Vec::new();
    let mut inputs = Vec::new();
    let mut shapes = 0;
    let mut bounds = [180.0_f64, 90.0, -180.0, -90.0];
    for (number, input) in found.iter().enumerate() {
        let (layer, file) = (&input.layer, format!("layer-{number}.fgb"));
        let Some(copied) = extract(tools, plan.format, input, &file)? else {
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
        inputs.push(json!({"file": file, "layer": input.name}).to_string());
        layers.push(LayerMeta {
            name: input.name.clone(),
            geometry: geometry(&layer.geometry_fields[0].shape),
            source: input.source.clone().unwrap_or_else(|| layer.source()),
            skipped: input.skipped,
            fields: layer.shown_fields().map(Field::meta).collect(),
        });
    }
    if layers.is_empty() {
        return Err(Failure::refused(NOTHING_TO_SHOW));
    }
    if plan.format.is_table() {
        // Its rows are in the copy now, and tippecanoe needs the room.
        fs::remove_file(tools.work().join(reader::TABLE))?;
    }

    let only_points = layers.iter().all(|layer| layer.geometry == "point");
    let least = least_zoom(bounds, only_points.then_some(shapes));
    let least = format!("--smallest-maximum-zoom-guess={least}");
    let mut code = make_tiles(tools, &["-zg", &least, "--extend-zooms-if-still-dropping"], &inputs)?;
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
fn extract(tools: &Tools, format: Format, input: &Input, file: &str) -> Result<Option<Copied>, Failure> {
    let layer = &input.layer;
    let shape = quoted(&layer.geometry_fields[0].name);
    let mut columns = vec![shape.clone()];
    columns.extend(layer.shown_fields().map(|field| quoted(&field.name)));
    let sql = format!(
        "SELECT {} FROM {} WHERE {shape} IS NOT NULL AND NOT ST_IsEmpty({shape})",
        columns.join(", "),
        quoted(&layer.name)
    );
    let mut args = format.open_options().to_vec();
    args.extend(input.config);
    args.extend(["-f", "FlatGeobuf", "-t_srs", "EPSG:4326", "-dim", "XY"]);
    // The first `-nlt` accepts layers that mix kinds of shapes, the second straightens curves.
    args.extend(["-nlt", "GEOMETRY", "-nlt", "CONVERT_TO_LINEAR", "-explodecollections"]);
    args.extend(["-lco", "SPATIAL_INDEX=NO"]);
    if let Some(system) = &input.system {
        args.extend(["-s_srs", system]);
    }
    if format == Format::Gpkg {
        args.extend(["-sql", &sql]);
    } else {
        // A box around everything leaves out empty shapes, at which FlatGeobuf breaks.
        args.extend(["-spat", "-1e300", "-1e300", "1e300", "1e300"]);
        args.extend(["-where", "OGR_GEOMETRY IS NOT NULL", "-mapFieldType", "Time=String"]);
    }
    args.extend([file, &input.path]);
    if tools.run("ogr2ogr", &args)?.code != 0 {
        return Err(Failure::refused(
            "This file is damaged or has shapes that cannot be placed on the map",
        ));
    }

    // Without rows, GDAL writes nothing at all.
    if fs::symlink_metadata(tools.work().join(file))?.len() == 0 {
        return Ok(None);
    }
    let finished = tools.run("ogrinfo", &["-json", "-if", "FlatGeobuf", file])?;
    let copied = finished.json::<Info>().filter(|_| finished.code == 0);
    let copied = copied.ok_or_else(|| format.damaged())?.layers.pop();
    Ok(copied.filter(|layer| layer.feature_count > 0).and_then(|layer| {
        Some(Copied {
            shapes: layer.feature_count,
            extent: layer.geometry_fields.first()?.extent?,
        })
    }))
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

fn info(tools: &Tools, format: Format, path: &str, config: &[&str]) -> Result<Info, Failure> {
    let args = [&["-json"], config, format.open_options(), &[path]].concat();
    let finished = tools.run("ogrinfo", &args)?;
    if finished.code != 0 {
        return Err(format.damaged());
    }
    finished.json().ok_or_else(|| format.damaged())
}
