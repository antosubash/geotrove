//! What lies along the dimensions of a NetCDF file: its places, times and levels.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use super::header::{Group, SOURCE, cut, is_usable};
use super::time::Clock;
use crate::job::{Failure, Tools};

/// A grid of the whole Earth with a place every 120 metres. `gdalmdiminfo` lists the places twice,
/// and more of them than this would be too long to read back.
pub const LONGEST_AXIS: u64 = 350_000;

#[derive(Deserialize)]
pub struct Dimension {
    pub name: String,
    pub full_name: String,
    pub size: u64,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    pub indexing_variable: Value,
}

impl Dimension {
    /// What its coordinate variable says, if it has one.
    pub fn about(&self, key: &str) -> Option<&str> {
        let variable = self.indexing_variable.as_object()?.values().next()?;
        variable
            .get(key)
            .or_else(|| variable.get("attributes")?.get(key))?
            .as_str()
    }

    pub fn is_time(&self) -> bool {
        self.kind == "TEMPORAL" || self.about("unit").is_some_and(|unit| unit.contains(" since "))
    }

    /// Whether this is the time of the values, and not another, such as when a forecast was made.
    pub fn is_the_time(&self) -> bool {
        self.about("standard_name") == Some("time") || ["time", "valid_time"].contains(&self.name.as_str())
    }

    pub fn is_x(&self) -> bool {
        self.kind == "HORIZONTAL_X" || self.is_in("degrees_east")
    }

    pub fn is_y(&self) -> bool {
        self.kind == "HORIZONTAL_Y" || self.is_in("degrees_north")
    }

    pub fn is_in(&self, degrees: &str) -> bool {
        // CF also writes these as `degree_north`, `degree_N` and `degreesN`.
        let unit = self.about("unit").unwrap_or_default().replace('_', "");
        let letter = degrees
            .trim_start_matches("degrees_")
            .chars()
            .next()
            .map(|first| first.to_ascii_uppercase());
        unit == degrees.replace('_', "")
            || unit == degrees.replace('_', "").replace("degrees", "degree")
            || letter.is_some_and(|letter| unit == format!("degree{letter}") || unit == format!("degrees{letter}"))
    }
}

pub struct File<'a> {
    pub tools: &'a Tools,
    pub group: Group,
    /// The values of dimensions that were read already, by the full name.
    pub values: HashMap<String, Vec<Value>>,
    /// The factor and offset of dimensions whose places are stored packed.
    pub packed: HashMap<String, (f64, f64)>,
}

impl File<'_> {
    pub fn dimension(&self, full_name: &str) -> Option<&Dimension> {
        self.group
            .dimensions
            .iter()
            .find(|dimension| dimension.full_name == full_name)
    }

    /// The values along a dimension. Nothing if the file does not name them.
    pub fn values(&mut self, full_name: &str) -> Result<Option<Vec<Value>>, Failure> {
        if let Some(values) = self.values.get(full_name) {
            return Ok(Some(values.clone()));
        }
        let Some(dimension) = self.dimension(full_name) else {
            return Ok(None);
        };
        let size = dimension.size;
        if dimension.indexing_variable.is_null() || !is_usable(&dimension.name) || size > LONGEST_AXIS {
            return Ok(None);
        }
        let array = format!("/{}", dimension.name);
        let source = format!("NETCDF:{SOURCE}");
        let args = ["-array", &array, "-detailed", "-nopretty", &source];
        let finished = self.tools.gdal(&["netCDF"], "gdalmdiminfo", &args)?;
        #[derive(Deserialize)]
        struct Values {
            #[serde(default)]
            values: Vec<Value>,
            scale: Option<f64>,
            offset: Option<f64>,
        }
        let found = finished.json::<Values>().filter(|_| finished.code == 0);
        // GDAL lists them as they are stored.
        let values = found.map(|found| {
            if found.scale.is_none() && found.offset.is_none() {
                return found.values;
            }
            let (scale, offset) = (found.scale.unwrap_or(1.0), found.offset.unwrap_or(0.0));
            self.packed.insert(full_name.to_owned(), (scale, offset));
            let unpacked = |value: &Value| value.as_f64().map_or(Value::Null, |v| (v * scale + offset).into());
            found.values.iter().map(unpacked).collect()
        });
        let values = values.filter(|values| values.len() as u64 == size);
        if let Some(values) = &values {
            self.values.insert(full_name.to_owned(), values.clone());
        }
        Ok(values)
    }

    /// Whether the places along a dimension are as far apart as GDAL takes them to be, which
    /// spreads them evenly from the first to the last.
    pub fn is_even(&mut self, full_name: &str) -> Result<bool, Failure> {
        let Some(values) = self.values(full_name)? else {
            return Ok(false);
        };
        let numbers: Vec<f64> = values.iter().filter_map(Value::as_f64).collect();
        let (Some(&first), Some(&last)) = (numbers.first(), numbers.last()) else {
            return Ok(false);
        };
        let step = (last - first) / (numbers.len().max(2) - 1) as f64;
        // No value is further from its even place than a quarter of a pixel.
        Ok(numbers.len() == values.len()
            && numbers.len() > 1
            && step != 0.0
            && (numbers.iter().enumerate())
                .all(|(index, number)| (number - first - step * index as f64).abs() < step.abs() / 4.0))
    }

    /// Where the grid lies, given where GDAL places it. GDAL places some packed grids, such as
    /// many projected ones, by the numbers that they stand for, and others by the stored numbers.
    /// Where it has taken the stored ones, this puts the meant ones in their place.
    pub fn placed(&mut self, y: &str, x: &str, gdal: [f64; 6]) -> Result<[f64; 6], Failure> {
        let mut transform = gdal;
        for (name, [origin, step], is_y) in [(x, [0, 1], false), (y, [3, 5], true)] {
            let Some(&(scale, offset)) = self.packed.get(name) else {
                continue;
            };
            let Some(values) = self.values(name)? else {
                continue;
            };
            let ends = values
                .first()
                .and_then(Value::as_f64)
                .zip(values.last().and_then(Value::as_f64));
            let Some((mut first, mut last)) = ends else {
                continue;
            };
            let stored = |value: f64| (value - offset) / scale;
            // GDAL gives the rows from north to south, which it tells from the stored numbers.
            if is_y && stored(last) > stored(first) {
                (first, last) = (last, first);
            }
            let between = (values.len().max(2) - 1) as f64;
            let across = (stored(last) - stored(first)) / between;
            let edge = stored(first) - across / 2.0;
            // GDAL turns kilometres into metres for some systems.
            let unit = self.dimension(name).and_then(|dimension| dimension.about("unit"));
            let factors: &[f64] = if unit == Some("km") { &[1.0, 1000.0] } else { &[1.0] };
            let is_stored = |factor: &f64| {
                let near = |a: f64, b: f64| (a - b * factor).abs() <= (across * factor).abs() / 100.0;
                near(gdal[origin], edge) && near(gdal[step], across)
            };
            if let Some(&factor) = factors.iter().find(|factor| is_stored(factor)) {
                let across = (last - first) / between;
                transform[origin] = (first - across / 2.0) * factor;
                transform[step] = across * factor;
            }
        }
        Ok(transform)
    }

    /// The times of a variable, as texts. A time that cannot be read is shown as the file has it.
    pub fn times(&mut self, full_name: &str, size: u64) -> Result<Vec<Option<String>>, Failure> {
        let values = self.values(full_name)?.unwrap_or_default();
        let dimension = self.dimension(full_name);
        let units = dimension
            .and_then(|dimension| dimension.about("unit"))
            .unwrap_or_default();
        let clock = Clock::new(units, dimension.and_then(|dimension| dimension.about("calendar")));
        Ok((0..size)
            .map(|step| {
                let value = values.get(step as usize)?;
                let read = value.as_f64().and_then(|number| clock.as_ref()?.text(number));
                Some(read.unwrap_or_else(|| cut(&format!("{} {units}", plain(value)))))
            })
            .collect())
    }

    /// What tells one level from another, such as `10 m`, for each place along a dimension.
    pub fn levels(&mut self, full_name: &str) -> Result<Vec<String>, Failure> {
        // A second time, such as when a forecast was made.
        if self.dimension(full_name).is_some_and(Dimension::is_time) {
            let size = self.dimension(full_name).map_or(0, |dimension| dimension.size);
            let name = self.dimension(full_name).map_or_else(String::new, |d| d.name.clone());
            let times = self.times(full_name, size)?;
            return Ok(times
                .into_iter()
                .map(|time| cut(&format!("{name} {}", time.unwrap_or_default())))
                .collect());
        }
        let values = self.values(full_name)?;
        let Some(dimension) = self.dimension(full_name) else {
            return Ok(Vec::new());
        };
        let unit = dimension.about("unit").filter(|unit| *unit != "1");
        let is_height = dimension.kind == "VERTICAL" || unit.is_some();
        Ok((0..dimension.size)
            .map(|index| {
                let value = values.as_ref().and_then(|values| values.get(index as usize));
                let value = value.map_or_else(|| (index + 1).to_string(), plain);
                let level = match unit {
                    Some(unit) => format!("{value} {unit}"),
                    None => value,
                };
                cut(&if is_height {
                    level
                } else {
                    format!("{} {level}", dimension.name)
                })
            })
            .collect())
    }
}

/// A number as people write it, without the digits that only a shorter number type brings.
fn plain(value: &Value) -> String {
    match value.as_f64() {
        Some(number) => {
            let rounded: f64 = format!("{number:.6e}").parse().unwrap_or(number);
            rounded.to_string()
        }
        None => value.as_str().map_or_else(|| value.to_string(), str::to_owned),
    }
}
