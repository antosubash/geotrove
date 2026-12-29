//! How a version looks on the map, as its owner saved it.

use geotrove_tiles::Ramp;
use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The saved look of one version. It can change, unlike the version's files.
#[model]
pub struct VersionStyle {
    pub id: u64,
    pub version_id: Uuid,
    /// A [`Style`].
    pub style: Value,
    /// Who saved it last.
    pub updated_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Style {
    /// A raster whose colours run between two values.
    Ramp {
        min: f64,
        max: f64,
        ramp: RampName,
        /// A value that is not drawn, such as that of a background.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hidden: Option<f64>,
    },
    /// A raster whose values stand for classes. Values without one are not drawn.
    Classes { classes: Vec<Class> },
    /// Layers that are not named look as they do without a style.
    Vector { layers: Vec<LayerStyle> },
    /// A NetCDF file, whose variables each have a look of their own. One that is not named looks as it does without a
    /// style.
    Series { variables: Vec<VariableStyle> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariableStyle {
    pub variable: String,
    /// Which of the levels of the variable, where the file has several.
    pub level: Option<String>,
    /// A ramp or classes.
    pub style: Box<Style>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RampName {
    Viridis,
    Magma,
    Grey,
}

impl From<RampName> for Ramp {
    fn from(name: RampName) -> Self {
        match name {
            RampName::Viridis => Self::Viridis,
            RampName::Magma => Self::Magma,
            RampName::Grey => Self::Grey,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Class {
    pub value: f64,
    /// `#rrggbb`.
    pub colour: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerStyle {
    pub layer: String,
    /// The colour of the layer, and of shapes that no stop colours.
    pub colour: Option<String>,
    pub mode: Mode,
    /// The column that the stops colour by.
    pub by: Option<String>,
    pub stops: Vec<Stop>,
    /// The column that is written next to each shape.
    pub label: Option<String>,
    /// The columns that a tap on a shape shows.
    pub popup: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// One colour for the whole layer.
    Single,
    /// A colour for each value.
    Categories,
    /// A colour from each number on, up to the next.
    Steps,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    /// A number, a text or a boolean, as the column holds it.
    pub value: Value,
    pub colour: String,
    pub label: Option<String>,
}
