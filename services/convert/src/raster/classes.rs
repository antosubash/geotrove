//! The classes that a raster brings along: a colour table, or the tables that ArcGIS and GDAL write beside a
//! file. The map draws them until its owner saves a style. They are only a suggestion, so a table that cannot be
//! read gives none and never fails the conversion.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::job::{Failure, Tools};

/// As many as a saved style takes.
const MOST: usize = 64;
/// Without labels, colours or a word that the values are themes, only a few values are read as classes.
const FEW: usize = 16;
const LONGEST_LABEL: usize = 100;
/// A table of values is far smaller.
const LARGEST_TABLE: u64 = 1024 * 1024;
/// Counting reads the whole file.
const COUNTING: Duration = Duration::from_mins(3);
const SOURCE: &str = "/source/source.tif";
const VAT: &str = "source.tif.vat.dbf";

/// The columns that hold the names of classes, the likeliest first.
const NAMES: [&str; 10] = [
    "class_name",
    "classname",
    "label",
    "class_names",
    "labels",
    "name",
    "category",
    "land_cover",
    "landcover",
    "class",
];

/// Told apart easily, for values that come without colours.
const COLOURS: [&str; 12] = [
    "#1b9e77", "#d95f02", "#7570b3", "#e7298a", "#66a61e", "#e6ab02", "#a6761d", "#1f78b4", "#b2df8a", "#fb9a99",
    "#cab2d6", "#666666",
];

#[derive(Debug, Serialize)]
pub struct Class {
    pub value: f64,
    /// `#rrggbb`.
    pub colour: String,
    pub label: Option<String>,
}

#[derive(Deserialize)]
struct Info {
    /// Where GDAL before 3.10 puts the table of a band.
    rat: Option<Table>,
    bands: Vec<Band>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Band {
    #[serde(rename = "type")]
    pixel_type: String,
    no_data_value: Option<Value>,
    color_table: Option<ColorTable>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    metadata: HashMap<String, Value>,
    rat: Option<Table>,
    histogram: Option<Histogram>,
}

#[derive(Deserialize)]
struct ColorTable {
    palette: String,
    entries: Vec<Vec<i64>>,
}

#[derive(Deserialize)]
struct Histogram {
    count: usize,
    min: f64,
    max: f64,
    buckets: Vec<u64>,
}

/// A raster attribute table, as `gdalinfo` gives it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Table {
    #[serde(default)]
    field_defn: Vec<Field>,
    #[serde(default)]
    row: Vec<Row>,
}

#[derive(Deserialize)]
struct Field {
    name: String,
    /// GDAL's `GFU_Name` is 2 and `GFU_MinMax` is 5.
    #[serde(default)]
    usage: i64,
}

#[derive(Deserialize)]
struct Row {
    f: Vec<Value>,
}

/// The same table, as `ogrinfo` reads it from a `.vat.dbf`.
#[derive(Deserialize)]
struct Dbf {
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
struct Layer {
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    properties: serde_json::Map<String, Value>,
}

/// What a table says: values in use, and the name of each that has one.
type Listed = BTreeMap<i64, Option<String>>;

/// The classes of the one band of `source.tif`, or none. Ask only for a file with one band.
pub fn of(tools: &Tools) -> Result<Vec<Class>, Failure> {
    let Some(info) = read(tools, &[])? else {
        return Ok(Vec::new());
    };
    let Some(band) = info.bands.first() else {
        return Ok(Vec::new());
    };
    if band.pixel_type.starts_with("Float") {
        return Ok(Vec::new());
    }
    let thematic = band.metadata.get("").and_then(|own| own["RepresentationType"].as_str());
    if thematic == Some("ATHEMATIC") {
        return Ok(Vec::new());
    }
    let thematic = thematic == Some("THEMATIC");
    let colours = band.color_table.as_ref().filter(|table| table.palette == "RGB");

    let tables = [band.rat.as_ref().or(info.rat.as_ref()).and_then(listed), dbf(tools)?];
    let has_names = |table: &Listed| table.values().any(Option::is_some);
    let table = tables.iter().flatten().find(|table| has_names(table));
    let table = table.or_else(|| tables.iter().flatten().next()).cloned();

    let mut values = match table {
        Some(values) => values,
        // Without a table, the values are those in the file. Only of 8-bit ones can all be told apart.
        None if matches!(band.pixel_type.as_str(), "Byte" | "UInt8" | "Int8")
            && (colours.is_some() || thematic || !band.categories.is_empty()) =>
        {
            counted(tools)?
        }
        None => return Ok(Vec::new()),
    };
    for (value, name) in &mut values {
        if name.is_none() {
            let category = usize::try_from(*value).ok().and_then(|at| band.categories.get(at));
            *name = category.and_then(|category| label(category));
        }
    }

    let no_data = band.no_data_value.as_ref().and_then(Value::as_f64);
    values.retain(|value, _| no_data != Some(*value as f64));
    let entry = |value: i64| colours?.entries.get(usize::try_from(value).ok()?);
    // Fully see-through in the colour table means that it is not drawn.
    values.retain(|value, _| entry(*value).is_none_or(|entry| entry.get(3) != Some(&0)));

    let is_told = colours.is_some() || thematic || values.values().any(Option::is_some);
    if values.len() > MOST || (!is_told && values.len() > FEW) {
        return Ok(Vec::new());
    }
    let classes = values.into_iter().enumerate().map(|(place, (value, name))| Class {
        value: value as f64,
        colour: entry(value)
            .and_then(|entry| colour(entry))
            .unwrap_or_else(|| COLOURS[place % COLOURS.len()].to_owned()),
        label: name,
    });

    Ok(classes.collect())
}

fn read(tools: &Tools, options: &[&str]) -> Result<Option<Info>, Failure> {
    let args = [&["-json"], options, &["-if", "GTiff", SOURCE]].concat();
    let finished = tools.gdal(&["GTiff"], "gdalinfo", &args)?;

    Ok(finished.json().filter(|_| finished.code == 0))
}

/// The values that pixels of an 8-bit file hold.
fn counted(tools: &Tools) -> Result<Listed, Failure> {
    let info = match tools.within(COUNTING, || read(tools, &["-hist"])) {
        Err(Failure::Cancelled) => return Err(Failure::Cancelled),
        info => info.ok().flatten(),
    };
    let Some(histogram) = info.and_then(|info| info.bands.into_iter().next()?.histogram) else {
        return Ok(Listed::new());
    };
    // One bucket for each value. A histogram that a file brought along may be any other.
    if histogram.count == 0 || (histogram.max - histogram.min - histogram.count as f64).abs() > 1e-6 {
        return Ok(Listed::new());
    }
    let first = (histogram.min + 0.5).round() as i64;
    let held = histogram.buckets.iter().enumerate().filter(|(_, pixels)| **pixels > 0);

    Ok(held.map(|(at, _)| (first.saturating_add(at as i64), None)).collect())
}

fn listed(table: &Table) -> Option<Listed> {
    let value = table.field_defn.iter().position(|field| field.usage == 5);
    let value = value.or_else(|| {
        let is_value = |field: &Field| field.name.eq_ignore_ascii_case("value");
        table.field_defn.iter().position(is_value)
    })?;
    let name = table.field_defn.iter().position(|field| field.usage == 2);
    let name = name.or_else(|| {
        NAMES.iter().find_map(|wanted| {
            let is_wanted = |field: &Field| field.name.eq_ignore_ascii_case(wanted);
            table.field_defn.iter().position(is_wanted)
        })
    });

    rows(table.row.iter().map(|row| {
        let name = name.and_then(|name| row.f.get(name));
        (row.f.get(value), name)
    }))
}

/// The table of the `.vat.dbf` beside the file, which GDAL before 3.11 does not read with it.
fn dbf(tools: &Tools) -> Result<Option<Listed>, Failure> {
    let is_small = fs::symlink_metadata(tools.source().join(VAT))
        .is_ok_and(|table| table.is_file() && table.len() <= LARGEST_TABLE);
    if !is_small {
        return Ok(None);
    }
    let path = format!("/source/{VAT}");
    let args = ["-json", "-features", "-al", "-if", "ESRI Shapefile", &path];
    let finished = tools.gdal(&["ESRI Shapefile"], "ogrinfo", &args)?;
    let found = finished.json::<Dbf>().filter(|_| finished.code == 0);
    let Some(layer) = found.and_then(|found| found.layers.into_iter().next()) else {
        return Ok(None);
    };
    let column = |feature: &Feature, wanted: &str| {
        let mut columns = feature.properties.iter();
        let found = columns.find(|(name, _)| name.eq_ignore_ascii_case(wanted));
        found.map(|(_, value)| value.clone())
    };
    let held: Vec<(Option<Value>, Option<Value>)> = layer
        .features
        .iter()
        .map(|feature| {
            let name = NAMES.iter().find_map(|wanted| column(feature, wanted));
            (column(feature, "value"), name)
        })
        .collect();

    Ok(rows(held.iter().map(|(value, name)| (value.as_ref(), name.as_ref()))))
}

/// Nothing for a table that names no whole value, or more values than make classes.
fn rows<'a>(rows: impl Iterator<Item = (Option<&'a Value>, Option<&'a Value>)>) -> Option<Listed> {
    let mut listed = Listed::new();
    for (value, name) in rows {
        let value = value?.as_f64().filter(|value| value.fract() == 0.0)?;
        listed.insert(value as i64, name.and_then(Value::as_str).and_then(label));
        // One more than fits, for the value without data.
        if listed.len() > MOST + 1 {
            return None;
        }
    }

    (!listed.is_empty()).then_some(listed)
}

fn label(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|letter| !letter.is_control()).collect();
    let text: String = text.trim().chars().take(LONGEST_LABEL).collect();

    (!text.is_empty()).then_some(text)
}

fn colour(entry: &[i64]) -> Option<String> {
    let [red, green, blue] = [0, 1, 2].map(|at| entry.get(at).and_then(|part| u8::try_from(*part).ok()));

    Some(format!("#{:02x}{:02x}{:02x}", red?, green?, blue?))
}
