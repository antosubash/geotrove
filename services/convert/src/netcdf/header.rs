//! Finds what a NetCDF file holds, without reading its maps.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::Range;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;

use super::axes::{Dimension, File, LONGEST_AXIS};
use super::unpack::Packing;
use crate::formats::Format;
use crate::job::{Failure, Tools};
use crate::raster::CoordinateSystem;

pub const SOURCE: &str = "/source/source.nc";
/// Longer names and titles from a file are cut, because every page of the dataset carries them.
const LONGEST_TEXT: usize = 200;
const MOST_LEFT_OUT: usize = 100;

pub struct Header {
    pub variables: Vec<Variable>,
    /// What the file holds and has no place on a map.
    pub left_out: Vec<String>,
}

/// One variable at one level.
pub struct Variable {
    pub name: String,
    pub title: String,
    pub unit: Option<String>,
    pub level: Option<String>,
    pub times: Vec<Option<String>>,
    pub area: Area,
    pub packing: Packing,
    /// GDAL numbers the maps of a variable along all its dimensions but the last two.
    first_band: u64,
    step_bands: u64,
    /// How many steps the file compresses together.
    pub chunk_steps: u64,
    /// The sizes of the dimensions other than the two of the grid, and which of them is the time.
    extra: Vec<u64>,
    time: Option<usize>,
}

impl Variable {
    pub fn source(&self) -> String {
        format!("NETCDF:\"{SOURCE}\":{}", self.name)
    }

    pub fn band(&self, step: usize) -> u64 {
        self.first_band + step as u64 * self.step_bands
    }

    /// The part of the variable that holds these steps, as `gdalmdimtranslate -array` takes it.
    pub fn view(&self, steps: &Range<usize>) -> String {
        let band = self.band(0) - 1;
        let part = |(index, &size): (usize, &u64)| match self.time {
            Some(time) if time == index => format!("{}:{}", steps.start, steps.end),
            _ => (band / self.extra[index + 1..].iter().product::<u64>() % size).to_string(),
        };
        let mut parts: Vec<String> = self.extra.iter().enumerate().map(part).collect();
        parts.extend([":".to_owned(), ":".to_owned()]);
        format!("name={},view=[{}]", self.name, parts.join(","))
    }

    pub fn pixel_bytes(&self) -> u64 {
        if self.packing.wide { 8 } else { 4 }
    }
}

/// Where the values of a variable lie.
#[derive(Clone)]
pub struct Area {
    pub size: [u64; 2],
    transform: [f64; 6],
    pub system: String,
}

impl Area {
    pub fn pixels(&self) -> u64 {
        self.size[0].saturating_mul(self.size[1])
    }

    /// West, north, east and south edges, in the order of `gdal_translate -a_ullr`.
    pub fn corners(&self) -> [f64; 4] {
        let [left, across, _, top, _, down] = self.transform;
        [
            left,
            top,
            left + across * self.size[0] as f64,
            top + down * self.size[1] as f64,
        ]
    }

    pub fn key(&self) -> String {
        format!("{:?} {:?} {}", self.size, self.transform, self.system)
    }
}

pub fn no_map() -> Failure {
    Failure::refused(
        "This file has no map in it: no variable has values on a grid of longitude and latitude, or of x and y",
    )
}

fn uneven_grid() -> Failure {
    Failure::refused("This file has a grid with uneven spacing. Put it on a regular grid and upload it again")
}

fn curved() -> Failure {
    Failure::refused("This file has a rotated or curved grid. Put it on a regular grid and upload it again")
}

/// What `gdalmdiminfo` says.
#[derive(Deserialize)]
pub struct Group {
    #[serde(default)]
    pub dimensions: Vec<Dimension>,
    #[serde(default, deserialize_with = "in_order")]
    arrays: Vec<(String, Array)>,
    #[serde(default)]
    groups: HashMap<String, Value>,
}

/// Keeps the order of the file, in which the first variable is mostly the main one.
fn in_order<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<(String, Array)>, D::Error> {
    struct InOrder;
    impl<'de> Visitor<'de> for InOrder {
        type Value = Vec<(String, Array)>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("arrays")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut all = Vec::new();
            while let Some(entry) = map.next_entry()? {
                all.push(entry);
            }
            Ok(all)
        }
    }
    deserializer.deserialize_map(InOrder)
}

#[derive(Deserialize)]
struct Array {
    /// A name such as `Int16`, or a description of a type that holds more than one number.
    datatype: Value,
    #[serde(default)]
    dimensions: Vec<String>,
    #[serde(default)]
    unit: Value,
    #[serde(default)]
    block_size: Vec<u64>,
}

/// What `gdalinfo` says about one variable.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raster {
    size: [u64; 2],
    coordinate_system: Option<CoordinateSystem>,
    geo_transform: Option<[f64; 6]>,
    #[serde(default)]
    metadata: HashMap<String, Value>,
    #[serde(default)]
    bands: Vec<Band>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Band {
    #[serde(rename = "type")]
    pixel_type: String,
    no_data_value: Option<Value>,
    scale: Option<f64>,
    offset: Option<f64>,
    #[serde(default)]
    metadata: HashMap<String, Value>,
}

impl Band {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.metadata.get("")?.get(name)?.as_str()
    }

    /// GDAL writes several numbers as `{1,2}`.
    fn numbers(&self, name: &str) -> Vec<f64> {
        let text = self.attribute(name).unwrap_or_default();
        let parts = text.trim_matches(['{', '}']).split(',');
        parts.filter_map(|part| part.trim().parse().ok()).collect()
    }

    fn packing(&self) -> Packing {
        let kind = self.pixel_type.as_str();
        // Limits of unsigned bytes are often written as signed ones.
        let unsigned = |number: f64| match kind {
            "Byte" | "UInt8" if number < 0.0 => number + 256.0,
            "UInt16" if number < 0.0 => number + 65536.0,
            _ => number,
        };
        let number = |value: &Value| value.as_str().map_or_else(|| value.as_f64(), |text| text.parse().ok());
        let mut empty: Vec<f64> = self.no_data_value.as_ref().and_then(number).into_iter().collect();
        empty.extend(self.numbers("_FillValue"));
        empty.extend(self.numbers("missing_value"));
        if self.attribute("_FillValue").is_none() {
            // What NetCDF puts where nothing was written. Bytes have no such number.
            empty.extend(match kind {
                "Float32" | "Float64" => Some(9.969_209_968_386_869e36),
                "Int16" => Some(-32767.0),
                // Signed numbers that are read as unsigned keep the fill of the signed ones.
                "UInt16" if self.attribute("_Unsigned") == Some("true") => Some(-32767.0),
                "UInt16" => Some(65535.0),
                "Int32" => Some(-2_147_483_647.0),
                "UInt32" => Some(4_294_967_295.0),
                _ => None,
            });
        }
        let mut valid = [f64::NEG_INFINITY, f64::INFINITY];
        if let [least, most] = self.numbers("valid_range")[..] {
            valid = [unsigned(least), unsigned(most)];
        }
        if let Some(&least) = self.numbers("valid_min").first() {
            valid[0] = unsigned(least);
        }
        if let Some(&most) = self.numbers("valid_max").first() {
            valid[1] = unsigned(most);
        }
        Packing {
            scale: self.scale.unwrap_or(1.0),
            offset: self.offset.unwrap_or(0.0),
            empty: empty.into_iter().map(unsigned).collect(),
            valid,
            decimal: kind.starts_with("Float"),
            wide: kind == "Float64",
        }
    }
}

pub fn cut(text: &str) -> String {
    text.trim().chars().take(LONGEST_TEXT).collect()
}

/// Whether GDAL finds a variable by this name. Quotes and colons would change what is opened.
pub fn is_usable(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_TEXT
        && name
            .chars()
            .all(|letter| letter.is_alphanumeric() || "_-.+ @".contains(letter))
}

pub fn read(tools: &Tools, most_maps: usize) -> Result<Header, Failure> {
    let damaged = || Format::Netcdf.damaged();
    // The prefix lets no other driver look at the file.
    let source = format!("NETCDF:{SOURCE}");
    let finished = tools.gdal(&["netCDF"], "gdalmdiminfo", &[&source])?;
    let group: Group = finished.json().filter(|_| finished.code == 0).ok_or_else(damaged)?;
    let mut file = File {
        tools,
        group,
        values: HashMap::new(),
        packed: HashMap::new(),
    };

    let coordinates: HashSet<&str> = file
        .group
        .dimensions
        .iter()
        .map(|dimension| dimension.name.as_str())
        .collect();
    let mut left_out = Vec::new();
    let mut grids = Vec::new();
    let mut rotated = false;
    for (name, array) in &file.group.arrays {
        let dimensions: Vec<_> = array
            .dimensions
            .iter()
            .filter_map(|name| file.dimension(name))
            .collect();
        rotated |= dimensions
            .iter()
            .any(|dimension| ["rlat", "rlon"].contains(&dimension.name.as_str()));
        let on_a_grid = match dimensions[..] {
            [.., y, x] => y.is_y() && x.is_x(),
            _ => false,
        };
        let is_number = array.datatype.as_str().is_some_and(|kind| kind != "String");
        if on_a_grid && is_number && is_usable(name) {
            // A variable along a time without any record has nothing to show.
            if dimensions.iter().any(|dimension| dimension.size == 0) {
                left_out.push(cut(name));
            } else {
                grids.push((name.clone(), array.dimensions.clone(), array.block_size.clone()));
            }
        } else if !coordinates.contains(name.as_str()) {
            left_out.push(cut(name));
        }
    }
    left_out.extend(file.group.groups.keys().map(|name| cut(name)));
    left_out.truncate(MOST_LEFT_OUT);

    // Two-dimensional longitudes and latitudes are how a curved grid says where it lies.
    let is_curved = rotated
        || file.group.arrays.iter().any(|(name, array)| {
            array.dimensions.len() == 2
                && !coordinates.contains(name.as_str())
                && matches!(array.unit.as_str(), Some("degrees_north" | "degrees_east"))
        });
    if grids.is_empty() {
        return Err(if is_curved { curved() } else { no_map() });
    }

    // Counted before the variables are read, which takes a program for each.
    let size = |name: &String| file.dimension(name).map_or(1, |dimension| dimension.size);
    let maps = grids.iter().map(|(_, dimensions, _)| {
        let extra = &dimensions[..dimensions.len() - 2];
        extra.iter().map(size).fold(1, u64::saturating_mul)
    });
    let maps = maps.fold(0, u64::saturating_add);
    if maps == 0 {
        return Err(no_map());
    }
    if maps > most_maps as u64 {
        return Err(Failure::refused(format!(
            "This file would make {maps} maps, and at most {most_maps} can be made. \
             Split it, for example into one file for each year or each variable"
        )));
    }

    let mut variables = Vec::new();
    let mut uneven = false;
    for (name, dimensions, blocks) in grids {
        for dimension in &dimensions[dimensions.len() - 2..] {
            if file.dimension(dimension).is_some_and(|d| d.size > LONGEST_AXIS) {
                return Err(Failure::refused(
                    "This file has more than 350000 places along one direction of its grid",
                ));
            }
        }
        let [extra @ .., y, x] = &dimensions[..] else {
            continue;
        };
        if !(file.is_even(y)? && file.is_even(x)?) {
            uneven = true;
            left_out.push(cut(&name));
            continue;
        }
        variables.extend(of_variable(&mut file, &name, &blocks, extra, y, x)?);
    }
    if variables.is_empty() {
        return Err(if is_curved {
            curved()
        } else if uneven {
            uneven_grid()
        } else {
            no_map()
        });
    }
    Ok(Header { variables, left_out })
}

/// One entry for each level of a variable.
fn of_variable(
    file: &mut File,
    name: &str,
    blocks: &[u64],
    extra: &[String],
    y: &str,
    x: &str,
) -> Result<Vec<Variable>, Failure> {
    let damaged = || Format::Netcdf.damaged();
    let source = format!("NETCDF:\"{SOURCE}\":{name}");
    let finished = file
        .tools
        .gdal(&["netCDF"], "gdalinfo", &["-json", "-if", "netCDF", &source])?;
    let raster: Raster = finished.json().filter(|_| finished.code == 0).ok_or_else(damaged)?;
    let band = raster.bands.first().ok_or_else(damaged)?;

    let global = raster.metadata.get("");
    let mapping = global.and_then(Value::as_object).into_iter().flatten();
    for (key, value) in mapping {
        if key.ends_with("#grid_mapping_name") && value.as_str() == Some("rotated_latitude_longitude") {
            return Err(curved());
        }
    }
    // GDAL gives none where the places are not quite evenly spaced.
    let transform = raster.geo_transform.ok_or_else(uneven_grid)?;
    if transform[2] != 0.0 || transform[4] != 0.0 {
        return Err(curved());
    }
    let system = raster.coordinate_system.filter(CoordinateSystem::is_on_earth);
    let in_degrees = file.dimension(x).is_some_and(|x| x.is_in("degrees_east"));
    let system = match system {
        Some(system) => system.wkt,
        // Most files name no system and give longitude and latitude, which means this one.
        None if in_degrees => "EPSG:4326".to_owned(),
        None => return Err(Failure::refused("This file has no coordinate system")),
    };
    let area = Area {
        size: raster.size,
        transform: file.placed(y, x, transform)?,
        system,
    };

    // One dimension of time. Every other that is not a place makes levels.
    let known: Vec<Option<&Dimension>> = extra.iter().map(|name| file.dimension(name)).collect();
    let time = (known
        .iter()
        .position(|d| d.is_some_and(|d| d.is_time() && d.is_the_time())))
    .or_else(|| known.iter().rposition(|d| d.is_some_and(Dimension::is_time)));
    let sizes: Vec<u64> = extra
        .iter()
        .map(|name| file.dimension(name).map_or(1, |d| d.size))
        .collect();
    let step = |index: usize| sizes[index + 1..].iter().product::<u64>();
    let times = match time {
        Some(index) => file.times(&extra[index], sizes[index])?,
        None => vec![None],
    };
    let step_bands = time.map_or(0, step);

    let title = band.attribute("long_name").or_else(|| band.attribute("standard_name"));
    let title = title
        .map(cut)
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| cut(name));
    let mut levels = vec![(Vec::new(), 1)];
    for (index, dimension) in extra.iter().enumerate() {
        if Some(index) == time {
            continue;
        }
        let names = file.levels(dimension)?;
        // One level at the surface says nothing that the name does not.
        let says_nothing = names.len() == 1 && names[0].split(' ').next() == Some("0");
        levels = levels
            .iter()
            .flat_map(|(labels, band): &(Vec<String>, u64)| {
                names.iter().enumerate().map(move |(at, label)| {
                    let mut labels = labels.clone();
                    if !says_nothing {
                        labels.push(label.clone());
                    }
                    (labels, band + at as u64 * step(index))
                })
            })
            .collect();
    }

    Ok(levels
        .into_iter()
        .map(|(labels, first_band)| {
            let level = (!labels.is_empty()).then(|| labels.join(", "));
            Variable {
                name: name.to_owned(),
                title: level
                    .as_ref()
                    .map_or_else(|| title.clone(), |level| format!("{title} at {level}")),
                unit: band.attribute("units").map(cut).filter(|unit| !unit.is_empty()),
                level,
                times: times.clone(),
                area: area.clone(),
                packing: band.packing(),
                first_band,
                step_bands,
                extra: sizes.clone(),
                time,
                chunk_steps: time.and_then(|index| blocks.get(index)).copied().unwrap_or(1),
            }
        })
        .collect())
}
