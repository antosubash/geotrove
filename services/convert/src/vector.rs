//! Makes map tiles in one PMTiles file.

use std::f64::consts::PI;
use std::fs;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::columns::{self, Cast, Declared};
use crate::formats::{self, Format};
use crate::job::{Failure, Tools};
use crate::notes::Notes;
use crate::raster::CoordinateSystem;
use crate::reader::{self, Table};
use crate::table;
use crate::values;

pub const OUTPUT: &str = "vector.pmtiles";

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

/// The longest list of columns in the query that copies a layer of a GeoPackage.
const LONGEST_SELECT: usize = 120_000;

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
    /// Set for a column that GDAL leaves out.
    #[serde(skip)]
    cast: Option<Cast>,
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
    coordinates: Option<[String; 2]>,
}

impl Input {
    /// The system of the file, where GDAL cannot find it out itself.
    pub fn system(&self) -> Option<&str> {
        self.system.as_deref()
    }

    /// What the table of this layer is made from.
    fn table_layer(&self) -> table::Layer<'_> {
        let shape = &self.layer.geometry_fields[0];
        let column = |field: &Field| (field.name.clone(), field.kind.clone(), field.sub_type.clone());
        table::Layer {
            path: &self.path,
            config: self.config,
            name: &self.layer.name,
            shape: &shape.name,
            columns: self.layer.shown_fields().map(column).collect(),
            select: self.layer.shown_fields().map(Field::select).collect(),
            crs: shape
                .coordinate_system
                .as_ref()
                .and_then(|system| system.projjson.clone()),
        }
    }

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
                    cast: None,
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
            coordinates: table.coordinates,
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
    // GDAL counts below zero what a layer whose query fails holds, such as a view with an unknown
    // function. With shapes, it must not pass for an empty one.
    if layers
        .iter()
        .any(|layer| !layer.geometry_fields.is_empty() && layer.feature_count < 0)
    {
        return Err(Failure::refused(
            "This file has a layer that cannot be read, such as a view. Save it as a table and upload the file again",
        ));
    }
    layers.retain(|layer| !layer.geometry_fields.is_empty() && layer.feature_count > 0);
    if format == Format::Gpkg {
        for layer in &mut layers {
            let declared = columns::declared(tools, format, path, config, &layer.name)?;
            layer.add_left_out(declared);
            // The query that copies the layer is one argument of a command, which Linux limits
            // to 128 kB.
            let query: usize = layer.shown_fields().map(|field| field.select().len() + 2).sum();
            if query > LONGEST_SELECT {
                return Err(Failure::refused("This file has too many columns"));
            }
            let other: Vec<&str> = layer
                .fields
                .iter()
                .filter(|field| field.cast == Some(Cast::Other))
                .map(|field| field.name.as_str())
                .collect();
            let binary = columns::binary(tools, format, path, config, &layer.name, &other)?;
            let binary: Vec<String> = binary.into_iter().map(str::to_owned).collect();
            layer.fields.retain(|field| !binary.contains(&field.name));
        }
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
    if format == Format::Gpkg {
        for layer in &layers {
            let columns: Vec<_> = layer.shown_fields().map(Field::checked).collect();
            values::check(tools, format, path, config, &layer.name, &columns)?;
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
        coordinates: None,
    };
    Ok(layers.into_iter().map(input).collect())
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
    /// The inputs of the plan that have a layer on the map, in the order of the layers.
    #[serde(skip)]
    drawn: Vec<usize>,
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
    /// Rows of a table without usable coordinates.
    #[serde(skip_serializing_if = "Option::is_none")]
    skipped: Option<i64>,
    /// The columns of longitude and latitude that the points of a table are made from.
    #[serde(skip_serializing_if = "Option::is_none")]
    coordinates: Option<[String; 2]>,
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

impl Meta {
    /// How many layers the map has.
    pub fn layers(&self) -> usize {
        self.layers.len()
    }
}

pub fn convert(tools: &Tools, plan: &Plan) -> Result<Meta, Failure> {
    let read;
    let found = if plan.format.is_table() {
        read = formats::read_table(tools, plan.format, false)?;
        &read
    } else {
        &plan.inputs
    };
    let mut layers = Vec::new();
    let mut inputs = Vec::new();
    let mut copies = Vec::new();
    let mut drawn = Vec::new();
    let mut shapes = 0;
    let mut bounds = [180.0_f64, 90.0, -180.0, -90.0];
    for (number, input) in found.iter().enumerate() {
        let (layer, file) = (&input.layer, format!("layer-{number}.fgb"));
        let Some(copied) = extract(tools, plan.format, input, &file)? else {
            continue;
        };
        if plan.format == Format::Shapefile {
            formats::check_text(tools, &file)?;
        }
        let [west, south, east, north] = on_the_map(copied.extent)
            .ok_or_else(|| Failure::refused("This file has coordinates that are not on the Earth"))?;
        bounds = [
            bounds[0].min(west),
            bounds[1].min(south),
            bounds[2].max(east),
            bounds[3].max(north),
        ];
        shapes += copied.shapes;
        drawn.push(number);
        inputs.push(json!({"file": file, "layer": input.name}).to_string());
        layers.push(LayerMeta {
            name: input.name.clone(),
            geometry: geometry(&layer.geometry_fields[0].shape),
            source: input.source.clone().unwrap_or_else(|| layer.source()),
            skipped: input.skipped,
            coordinates: input.coordinates.clone(),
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
    if plan.format.is_table() {
        // Its rows are in the copy now, and tippecanoe needs the room.
        fs::remove_file(tools.work().join(reader::TABLE))?;
    }

    let only_points = layers.iter().all(|layer| layer.geometry == "point");
    let least = least_zoom(bounds, only_points.then_some(shapes));
    if make_fitting_tiles(tools, least, &inputs)? != 0 {
        return Err(Failure::refused("This file could not be turned into map tiles"));
    }
    let Notes {
        minzoom,
        maxzoom,
        complete_from,
    } = Notes::read(&tools.work().join(OUTPUT))?;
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
        drawn,
    })
}

/// Writes the attribute table of each layer of the map. It needs the reader, so only a job does this.
pub fn write_tables(tools: &Tools, plan: &Plan, meta: &Meta) -> Result<(), Failure> {
    // Only the map is needed from here on.
    tools.clear_all_but(OUTPUT)?;
    fs::create_dir(tools.work().join("tmp"))?;
    // A CSV or GeoParquet file has one layer.
    if plan.format.is_table() {
        return table::from_upload(tools, plan.format, 0);
    }
    for (number, &input) in meta.drawn.iter().enumerate() {
        table::from_layer(tools, plan.format, plan.inputs[input].table_layer(), number)?;
    }
    Ok(())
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
fn extract(tools: &Tools, format: Format, input: &Input, file: &str) -> Result<Option<Copied>, Failure> {
    let layer = &input.layer;
    let shape = quoted(&layer.geometry_fields[0].name);
    let mut columns = vec![shape.clone()];
    columns.extend(layer.shown_fields().map(Field::select));
    let sql = format!(
        "SELECT {} FROM {} AS {} WHERE {shape} IS NOT NULL AND NOT ST_IsEmpty({shape})",
        columns.join(", "),
        quoted(&layer.name),
        columns::SOURCE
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
    // GDAL reads numbers that do not fit these types, and a copy with the type would cut them.
    let mut types = String::from("Integer(Int16)=Integer64,Real(Float32)=Real");
    if format == Format::Gpkg {
        args.extend(["-sql", &sql]);
    } else {
        // A box around everything leaves out empty shapes, at which FlatGeobuf breaks.
        args.extend(["-spat", "-1e300", "-1e300", "1e300", "1e300"]);
        args.extend(["-where", "OGR_GEOMETRY IS NOT NULL"]);
        types.push_str(",Time=String");
    }
    args.extend(["-mapFieldType", &types]);
    args.extend([file, &input.path]);
    let drivers = [format.driver(), "FlatGeobuf"];
    formats::check_copy(format, &tools.gdal(&drivers, "ogr2ogr", &args)?)?;

    // Without rows, GDAL writes nothing at all.
    if fs::symlink_metadata(tools.work().join(file))?.len() == 0 {
        return Ok(None);
    }
    let finished = tools.gdal(&["FlatGeobuf"], "ogrinfo", &["-json", "-if", "FlatGeobuf", file])?;
    let copied = finished.json::<Info>().filter(|_| finished.code == 0);
    let copied = copied.ok_or_else(|| format.damaged())?.layers.pop();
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
    // Nothing uses the samples of all values, which can be long.
    args.push("--no-tile-stats");
    // Without this, points are thinned at every zoom level below the last, so that a few hundred of them look like
    // nothing. A tile that is too large still loses the densest ones.
    args.push("--drop-rate=1");
    args.extend(options);
    for input in inputs {
        args.extend(["-L", input]);
    }
    tools.run("tippecanoe", &args).map(|finished| finished.code)
}

/// Counts the lines and polygons of a copied layer that are smaller than the grid of the last zoom
/// level, 4096 steps to a tile. Tippecanoe leaves most of them out without a note. This does not count long slivers.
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
        // For the functions in this query, which reads our own copy.
        "--config",
        "SPATIALITE_LOAD",
        "YES",
        "-dialect",
        "SQLite",
        "-sql",
        &sql,
        file,
    ];
    let counted = tools
        .gdal(&["FlatGeobuf", "SQLite"], "ogrinfo", &args)?
        .json::<Counted>();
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
pub fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl Layer {
    /// Adds the columns that GDAL does not report, and puts all in the order of the database.
    fn add_left_out(&mut self, declared: Vec<Declared>) {
        let mut fields = std::mem::take(&mut self.fields);
        for column in &declared {
            let name = &column.name;
            let shape = self.geometry_fields.iter().any(|shape| &shape.name == name);
            let known = fields.iter().any(|field| &field.name == name);
            if let Some(cast) = column.cast().filter(|_| !shape && !known) {
                fields.push(Field {
                    name: name.clone(),
                    kind: cast.kind().to_owned(),
                    sub_type: None,
                    cast: Some(cast),
                });
            }
        }
        let place = |field: &Field| declared.iter().position(|column| column.name == field.name);
        fields.sort_by_key(|field| place(field).unwrap_or(usize::MAX));
        self.fields = fields;
    }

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
    /// The column in the query that copies the layer.
    fn select(&self) -> String {
        match self.cast {
            Some(cast) => cast.select(&self.name),
            None => quoted(&self.name),
        }
    }

    fn checked(&self) -> values::Column<'_> {
        values::Column {
            name: &self.name,
            kind: &self.kind,
            sub_type: self.sub_type.as_deref(),
        }
    }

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
    let finished = tools.gdal(&[format.driver()], "ogrinfo", &args)?;
    if finished.code != 0 {
        return Err(format.damaged());
    }
    finished.json().ok_or_else(|| format.damaged())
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

        let meta = plan(&tools, Format::Gpkg)
            .and_then(|plan| convert(&tools, &plan))
            .ok()
            .unwrap();
        assert!((4..12).contains(&meta.maxzoom), "{}", meta.maxzoom);
        assert_eq!(meta.complete_from, Some(0));
        assert_eq!(meta.layers[0].too_small, Some(1));
        assert_eq!(shapes_in_last_tile(folder.path(), meta.maxzoom), 3000);

        let input = json!({"file": "layer-0.fgb", "layer": "stacked"}).to_string();
        let small = ["-z1", "--force", "--maximum-tile-bytes=20000"];
        assert!(matches!(make_tiles(&tools, &small, &[input]), Ok(0)));
        assert!(shapes_in_last_tile(folder.path(), 1) < 3000);
        assert_eq!(Notes::read(&tools.work().join(OUTPUT)).unwrap().complete_from, None);
    }

    #[test]
    fn a_file_that_fits_no_zoom_level_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let tools = Tools::for_test(folder.path(), 1_600_000);
        stacked(folder.path(), 3000, 1.0);
        let result = plan(&tools, Format::Gpkg).and_then(|plan| convert(&tools, &plan));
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
        let meta = plan(&tools, Format::Gpkg)
            .and_then(|plan| convert(&tools, &plan))
            .ok()
            .unwrap();
        assert_eq!(meta.layers[0].fields[0].name, "Geometry");
        assert_eq!(meta.layers[0].too_small, None);
    }
}
