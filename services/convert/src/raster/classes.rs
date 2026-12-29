//! The classes that a raster brings along: a colour table, or the tables that ArcGIS and GDAL write beside a
//! file. The map draws them until its owner saves a style. They are only a suggestion, so a table that cannot be
//! read gives none and never fails the conversion.
//!
//! A value without a class is not drawn. So a table is checked against the pixels, because it may be older than
//! they are, or name only some of them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Write;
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
/// Checking the values reads the whole file.
const LOOKING: Duration = Duration::from_mins(3);
const SOURCE: &str = "/source/source.tif";
const VAT: &str = "source.tif.vat.dbf";
/// Shows the file through a table of values, so that GDAL can answer questions about them.
const VIEW: &str = "view.vrt";
/// GDAL looks values up as 32-bit decimals, which tell whole numbers apart only up to here.
const EXACT: u64 = 1 << 24;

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
    size: [u64; 2],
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
    computed_max: Option<f64>,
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

/// Values, and the name of each that has one.
type Listed = BTreeMap<i64, Option<String>>;

/// What a table beside the file says.
struct Listing {
    names: Listed,
    /// The values that it counts no pixel of. Such counts may be old, or never made.
    unused: BTreeSet<i64>,
}

/// The classes of the one band of `source.tif`, or none. Ask only for a file with one band.
pub fn of(tools: &Tools) -> Result<Vec<Class>, Failure> {
    match tools.within(LOOKING, || found(tools)) {
        Err(Failure::Cancelled) => Err(Failure::Cancelled),
        // The file is to blame, so it goes without classes. A fault of the system is tried again.
        Err(Failure::Refused(_) | Failure::TooLarge) => Ok(Vec::new()),
        classes => classes,
    }
}

fn found(tools: &Tools) -> Result<Vec<Class>, Failure> {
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
    let mut no_data = band.no_data_value.as_ref().and_then(Value::as_f64);
    // ArcGIS writes the empty value of a signed byte as if the byte had no sign.
    if band.pixel_type == "Int8" {
        no_data = no_data.map(|value| if value > 127.0 { value - 256.0 } else { value });
    }

    let tables = [band.rat.as_ref().or(info.rat.as_ref()).and_then(listed), dbf(tools)?];
    let has_names = |table: &Listing| table.names.values().any(Option::is_some);
    let table = tables.iter().flatten().find(|table| has_names(table));
    let table = table.or_else(|| tables.iter().flatten().next());
    if table.is_none() && colours.is_none() && !thematic && band.categories.is_empty() {
        return Ok(Vec::new());
    }

    // The values of 8-bit pixels can all be told apart, so the file says which there are. Of wider ones, only a
    // table can, and it must list all of them.
    let is_byte = matches!(band.pixel_type.as_str(), "Byte" | "UInt8" | "Int8");
    let mut values = match table {
        _ if is_byte => counted(tools, info.size, band.pixel_type == "Int8")?,
        Some(table) => {
            let mut used = table.names.clone();
            used.retain(|value, _| !table.unused.contains(value));
            if used.is_empty() { table.names.clone() } else { used }
        }
        None => return Ok(Vec::new()),
    };
    values.retain(|value, _| no_data != Some(*value as f64));
    if values.is_empty() || values.len() > MOST {
        return Ok(Vec::new());
    }
    if !is_byte && has_unlisted(tools, info.size, &values, no_data)? {
        return Ok(Vec::new());
    }
    for (value, name) in &mut values {
        let listed = table.and_then(|table| table.names.get(value).cloned().flatten());
        let category = || {
            let category = usize::try_from(*value).ok().and_then(|at| band.categories.get(at));
            category.and_then(|category| label(category))
        };
        *name = listed.or_else(category);
    }

    let entry = |value: i64| colours?.entries.get(usize::try_from(value).ok()?);
    // Fully see-through in the colour table means that it is not drawn.
    values.retain(|value, _| entry(*value).is_none_or(|entry| entry.get(3) != Some(&0)));

    let is_told = colours.is_some() || thematic || values.values().any(Option::is_some);
    if !is_told && values.len() > FEW {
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
fn counted(tools: &Tools, size: [u64; 2], is_signed: bool) -> Result<Listed, Failure> {
    // Without what the files beside it say, because a histogram saved there may be rough or old. GDAL counts
    // signed bytes in buckets that are not one value wide, so it sees them without their sign.
    let info = if is_signed {
        view(tools, size, "-128:0,127:255", "-hist")?
    } else {
        read(tools, &["--config", "GDAL_PAM_ENABLED", "NO", "-hist"])?
    };
    let Some(histogram) = info.and_then(|info| info.bands.into_iter().next()?.histogram) else {
        return Ok(Listed::new());
    };
    // One bucket for each value.
    if histogram.count == 0 || (histogram.max - histogram.min - histogram.count as f64).abs() > 1e-6 {
        return Ok(Listed::new());
    }
    let shift = if is_signed { 128 } else { 0 };
    let first = (histogram.min + 0.5).round() as i64 - shift;
    let held = histogram.buckets.iter().enumerate().filter(|(_, pixels)| **pixels > 0);

    Ok(held.map(|(at, _)| (first.saturating_add(at as i64), None)).collect())
}

/// Whether a pixel holds a value that is neither listed nor that of empty pixels.
fn has_unlisted(tools: &Tools, size: [u64; 2], listed: &Listed, no_data: Option<f64>) -> Result<bool, Failure> {
    let mut known: BTreeSet<i64> = listed.keys().copied().collect();
    known.extend(no_data.filter(|value| value.fract() == 0.0).map(|value| value as i64));
    // Each point of the table is a value and what it is shown as. Between points the answer runs straight, so
    // the neighbours of each listed value are points too.
    if known.iter().any(|value| value.unsigned_abs() >= EXACT) {
        return Ok(true);
    }
    let mut points = BTreeMap::new();
    for value in &known {
        for near in [value.saturating_sub(1), value.saturating_add(1)] {
            points.insert(near, u8::from(!known.contains(&near)));
        }
        points.insert(*value, 0);
    }
    let points: Vec<String> = points.iter().map(|(value, shown)| format!("{value}:{shown}")).collect();
    let info = view(tools, size, &points.join(","), "-mm")?;
    let highest = info.and_then(|info| info.bands.first()?.computed_max);

    Ok(highest != Some(0.0))
}

/// What `gdalinfo` says with this option about the file as a table of `value:shown` points turns it into bytes.
fn view(tools: &Tools, [width, height]: [u64; 2], points: &str, option: &str) -> Result<Option<Info>, Failure> {
    let vrt = format!(
        "<VRTDataset rasterXSize=\"{width}\" rasterYSize=\"{height}\"><VRTRasterBand dataType=\"Byte\" band=\"1\">\
         <ComplexSource><SourceFilename>{SOURCE}</SourceFilename><SourceBand>1</SourceBand><LUT>{points}</LUT>\
         </ComplexSource></VRTRasterBand></VRTDataset>"
    );
    // What the sandbox left under this name may be a link to another file.
    let file = tools.work().join(VIEW);
    let _ = fs::remove_file(&file);
    fs::File::create_new(&file)?.write_all(vrt.as_bytes())?;
    let args = [
        "-json",
        "--config",
        "GDAL_PAM_ENABLED",
        "NO",
        option,
        "-if",
        "VRT",
        VIEW,
    ];
    let finished = tools.gdal(&["VRT", "GTiff"], "gdalinfo", &args)?;

    Ok(finished.json().filter(|_| finished.code == 0))
}

fn listed(table: &Table) -> Option<Listing> {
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

    let count = table.field_defn.iter().position(|field| {
        // GDAL's `GFU_PixelCount`.
        field.usage == 1 || field.name.eq_ignore_ascii_case("count")
    });

    rows(table.row.iter().map(|row| {
        let part = |column: Option<usize>| column.and_then(|column| row.f.get(column));
        (row.f.get(value), part(name), part(count))
    }))
}

/// The table of the `.vat.dbf` beside the file, which GDAL before 3.11 does not read with it.
fn dbf(tools: &Tools) -> Result<Option<Listing>, Failure> {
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
    let held: Vec<(Option<Value>, Option<Value>, Option<Value>)> = layer
        .features
        .iter()
        .map(|feature| {
            let name = NAMES.iter().find_map(|wanted| column(feature, wanted));
            (column(feature, "value"), name, column(feature, "count"))
        })
        .collect();

    let held = held.iter();
    Ok(rows(held.map(|(value, name, count)| {
        (value.as_ref(), name.as_ref(), count.as_ref())
    })))
}

/// Nothing for a table that names no whole value.
fn rows<'a>(rows: impl Iterator<Item = (Option<&'a Value>, Option<&'a Value>, Option<&'a Value>)>) -> Option<Listing> {
    let mut listing = Listing {
        names: Listed::new(),
        unused: BTreeSet::new(),
    };
    for (value, name, count) in rows {
        let value = value?.as_f64().filter(|value| value.fract() == 0.0)? as i64;
        listing
            .names
            .insert(value, name.and_then(Value::as_str).and_then(label));
        if count.and_then(Value::as_f64) == Some(0.0) {
            listing.unused.insert(value);
        }
    }

    (!listing.names.is_empty()).then_some(listing)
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
