//! What the converter found out about a version, as stored in `dataset_versions.meta`.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::models::{DatasetVersion, Kind, Status};

/// The last zoom level of the converter's map grid.
const LAST_ZOOM: u8 = 24;

/// Fields that are not known here are ignored, because more may follow.
#[derive(Clone, Debug, PartialEq)]
pub enum Meta {
    Raster(RasterMeta),
    Vector(VectorMeta),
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
    /// Reads the converter's answer and checks that a map can use it.
    pub fn read(kind: Kind, value: &Value) -> laravel::Result<Self> {
        let meta = match kind {
            Kind::Raster => Self::Raster(RasterMeta::deserialize(value)?),
            Kind::Vector => Self::Vector(VectorMeta::deserialize(value)?),
            Kind::Images => return Err(laravel::Error::msg("an archive of photos has no such facts")),
        };

        let is_usable = meta.extent().is_usable()
            && match &meta {
                Self::Raster(raster) => raster.bands > 0 && raster.min <= raster.max,
                Self::Vector(vector) => !vector.layers.is_empty(),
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

    pub fn extent(&self) -> &Extent {
        match self {
            Self::Raster(raster) => &raster.extent,
            Self::Vector(vector) => &vector.extent,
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
