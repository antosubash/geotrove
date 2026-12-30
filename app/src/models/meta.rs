//! What the converter found out about a version, as stored in `dataset_versions.meta`.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::models::{Class, DatasetVersion, Kind, Status};

/// The last zoom level of the converter's map grid.
const LAST_ZOOM: u8 = 24;

/// Fields that are not known here are ignored, because more may follow.
#[derive(Clone, Debug, PartialEq)]
pub enum Meta {
    Raster(RasterMeta),
    Vector(VectorMeta),
    Table(TableMeta),
}

/// Rows without places.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableMeta {
    /// A list, as of a map, so that one upload can hold several tables one day.
    pub layers: Vec<TableLayer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableLayer {
    pub name: String,
    pub source: TableSource,
}

/// The original table.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableSource {
    pub rows: u64,
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RasterMeta {
    /// Counts the alpha band too.
    pub bands: u32,
    pub dtype: PixelType,
    /// The value of pixels without data, which may be NaN.
    #[serde(deserialize_with = "number_or_text")]
    pub nodata: Option<f64>,
    pub alpha: bool,
    /// The 2nd percentile of the first band.
    pub min: f64,
    /// The 98th percentile of the first band.
    pub max: f64,
    #[serde(flatten)]
    pub extent: Extent,
    pub source: RasterSource,
    /// The classes that the file brings along, which the map draws until a style is saved.
    #[serde(default)]
    pub classes: Vec<Class>,
    /// Only for a file with more than one map, such as NetCDF. The other fields are about the first map then.
    pub series: Option<Series>,
}

/// The most maps of one version, as the converter keeps to it too.
const MOST_MAPS: usize = 1000;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Series {
    pub variables: Vec<Variable>,
    /// What the file holds and no map shows.
    #[serde(default)]
    pub left_out: Vec<String>,
}

/// One variable of a NetCDF file, with a map for each of its time steps.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Variable {
    pub name: String,
    pub title: String,
    pub unit: Option<String>,
    /// Such as a depth, where the file has several.
    pub level: Option<String>,
    /// The 2nd and the 98th percentile over all steps.
    pub min: f64,
    pub max: f64,
    /// As texts, because some calendars have years of 360 days. Nothing for a variable without time.
    pub times: Vec<Option<String>>,
}

/// Which map of a raster: the place of its variable and of its time step, both from 0. A file with one map has
/// only the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MapAt {
    pub variable: usize,
    pub step: usize,
}

impl MapAt {
    /// What a request names. What it leaves out is 0, and `None` means that no map can have this name.
    pub fn asked(variable: Option<&str>, step: Option<&str>) -> Option<Self> {
        let place = |asked: Option<&str>| asked.map_or(Some(0), |text| text.parse().ok());

        Some(Self {
            variable: place(variable)?,
            step: place(step)?,
        })
    }

    /// The name of the map's file.
    fn name(self) -> String {
        format!("raster-{}-{}.tif", self.variable, self.step)
    }
}

impl RasterMeta {
    /// The name of the file that holds this map, or `None` if there is no such map.
    pub fn map_name(&self, at: MapAt) -> Option<String> {
        match &self.series {
            None => (at == MapAt::default()).then(|| "raster.tif".to_owned()),
            Some(series) => {
                let variable = series.variables.get(at.variable)?;
                (at.step < variable.times.len()).then(|| at.name())
            }
        }
    }

    /// The names of the files of all maps.
    pub fn map_names(&self) -> Vec<String> {
        match &self.series {
            None => vec!["raster.tif".to_owned()],
            Some(series) => series
                .variables
                .iter()
                .enumerate()
                .flat_map(|(variable, of)| (0..of.times.len()).map(move |step| MapAt { variable, step }.name()))
                .collect(),
        }
    }

    /// The values that the colours of this map run between, if nobody says otherwise.
    pub fn range(&self, at: MapAt) -> (f64, f64) {
        self.series
            .as_ref()
            .and_then(|series| series.variables.get(at.variable))
            .map_or((self.min, self.max), |variable| (variable.min, variable.max))
    }
}

impl Series {
    fn is_usable(&self) -> bool {
        let maps = self.variables.iter().map(|variable| variable.times.len());

        !self.variables.is_empty()
            && maps.clone().all(|steps| steps > 0)
            && maps.sum::<usize>() <= MOST_MAPS
            && self.variables.iter().all(|variable| variable.min <= variable.max)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PixelType {
    UInt8,
    Int8,
    UInt16,
    Int16,
    UInt32,
    Int32,
    Float32,
    Float64,
}

/// The original raster.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RasterSource {
    /// A code such as `EPSG:3035`, or the whole definition (WKT) if there is none.
    pub crs: String,
    pub bands: u32,
    pub width: u64,
    pub height: u64,
    /// Across and down, in the units of `crs`.
    pub pixel_size: [f64; 2],
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VectorMeta {
    pub layers: Vec<Layer>,
    /// How many of the layers have their attribute table stored, counted from the first. None in
    /// versions that were converted before tables were kept.
    #[serde(default)]
    pub tables: usize,
    /// How many of the layers have their shapes stored so that they can be searched by area, counted from the first.
    /// None in versions that were converted before.
    #[serde(default)]
    pub features: usize,
    /// From this zoom level on, no shape is left out for lack of room. Nothing if some are left out
    /// even at the last level, or if it is not known.
    pub complete_from: Option<u8>,
    #[serde(flatten)]
    pub extent: Extent,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Layer {
    pub name: String,
    pub geometry: Geometry,
    /// The columns that are in the tiles.
    pub fields: Vec<Field>,
    /// How many shapes, or parts of them, are too small for the last zoom level, so that the map may not show them.
    /// Nothing if it is not known.
    pub too_small: Option<u64>,
    pub source: LayerSource,
    /// Rows of a table that have no usable coordinates, so they are not on the map.
    pub skipped: Option<u64>,
    /// The columns of longitude and latitude that the points of a table are made from.
    pub coordinates: Option<[String; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Geometry {
    Point,
    Line,
    Polygon,
    Mixed,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: FieldType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    Number,
    String,
    Boolean,
}

/// The original layer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LayerSource {
    /// As in [`RasterSource::crs`].
    pub crs: String,
    pub rows: u64,
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Column {
    pub name: String,
    /// GDAL's name, such as `Integer64` or `DateTime`.
    #[serde(rename = "type")]
    pub kind: String,
}

/// Where a map shows the data.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Extent {
    pub minzoom: u8,
    pub maxzoom: u8,
    /// West, south, east and north in degrees. Data across longitude 180 reaches from -180 to 180.
    pub bounds: [f64; 4],
}

impl Meta {
    /// Reads the converter's answer and checks that it can be used.
    pub fn read(kind: Kind, value: &Value) -> laravel::Result<Self> {
        let meta = match kind {
            Kind::Raster => Self::Raster(RasterMeta::deserialize(value)?),
            Kind::Vector => Self::Vector(VectorMeta::deserialize(value)?),
            Kind::Table => Self::Table(TableMeta::deserialize(value)?),
            Kind::Images => return Err(laravel::Error::msg("an archive of photos has no such facts")),
        };

        let is_usable = meta.extent().is_none_or(Extent::is_usable)
            && match &meta {
                Self::Raster(raster) => {
                    raster.bands > 0 && raster.min <= raster.max && raster.series.as_ref().is_none_or(Series::is_usable)
                }
                Self::Vector(vector) => !vector.layers.is_empty(),
                Self::Table(table) => !table.layers.is_empty(),
            };
        if !is_usable {
            return Err(laravel::Error::msg("the facts about a file are out of range"));
        }

        Ok(meta)
    }

    /// Fails if the version is not `ready`.
    pub fn of(version: &DatasetVersion) -> laravel::Result<Self> {
        let value = version
            .meta
            .as_ref()
            .filter(|_| version.status == Status::Ready)
            .ok_or_else(|| laravel::Error::msg("the version is not ready"))?;

        Self::read(version.kind, value)
    }

    /// Where a map shows the data. A table has no places.
    pub fn extent(&self) -> Option<&Extent> {
        match self {
            Self::Raster(raster) => Some(&raster.extent),
            Self::Vector(vector) => Some(&vector.extent),
            Self::Table(_) => None,
        }
    }

    /// The layers whose rows are stored, in their order: each one's name and columns.
    pub fn tables(&self) -> Vec<(&str, &[Column])> {
        match self {
            Self::Raster(_) => Vec::new(),
            Self::Vector(vector) => vector
                .layers
                .iter()
                .take(vector.tables)
                .map(|layer| (layer.name.as_str(), layer.source.columns.as_slice()))
                .collect(),
            Self::Table(table) => table
                .layers
                .iter()
                .map(|layer| (layer.name.as_str(), layer.source.columns.as_slice()))
                .collect(),
        }
    }
}

impl Extent {
    fn is_usable(&self) -> bool {
        let [west, south, east, north] = self.bounds;

        self.minzoom <= self.maxzoom
            && self.maxzoom <= LAST_ZOOM
            && -180.0 <= west
            && west <= east
            && east <= 180.0
            && -90.0 <= south
            && south <= north
            && north <= 90.0
    }
}

/// JSON has no number for NaN and infinity, so the converter writes them as text.
fn number_or_text<'de, D: Deserializer<'de>>(value: D) -> Result<Option<f64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumberOrText {
        Number(f64),
        Text(String),
    }

    Ok(match Option::deserialize(value)? {
        None => None,
        Some(NumberOrText::Number(number)) => Some(number),
        Some(NumberOrText::Text(text)) => Some(text.parse().map_err(serde::de::Error::custom)?),
    })
}
