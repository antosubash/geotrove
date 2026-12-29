//! Saved styles: how one is checked against a file, stored and found again. Only `save` and `forget`
//! check access.

use std::collections::HashSet;

use geotrove_tiles::Ramp;
use laravel::db;
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::meta::{FieldType, Layer, RasterMeta};
use crate::models::{
    Class, Dataset, DatasetVersion, LayerStyle, Meta, Mode, RampName, Stop, Style, VariableStyle, VersionStyle,
};
use crate::policies::Visitor;
use crate::services::deletions;
use crate::services::series_styles::{self as series, first};
use crate::services::tiles::Colouring;
use crate::validation::Storable;

/// The most classes of a raster, and the most stops or popup columns of a layer.
pub const MOST: usize = 64;
/// Far more layers than a map can show apart.
const MOST_LAYERS: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum StyleKind {
    Ramp,
    Classes,
    Vector,
    Series,
}

/// A style as the editor sends it.
#[laravel::input]
#[validate(anyone)]
pub struct StyleForm {
    #[serde(rename = "type")]
    kind: StyleKind,
    min: Option<f64>,
    max: Option<f64>,
    ramp: Option<RampName>,
    hidden: Option<f64>,
    #[validate(max_items(64), label = "classes")]
    classes: Option<Vec<ClassForm>>,
    #[validate(max_items(1000), distinct(layer), label = "layers")]
    layers: Option<Vec<LayerForm>>,
    #[validate(max_items(1000), label = "variables")]
    variables: Option<Vec<VariableForm>>,
}

/// The style of one variable of a NetCDF file.
#[laravel::input]
pub struct VariableForm {
    #[validate(required, max_length(1000), Storable, label = "variable")]
    variable: String,
    #[validate(max_length(1000), Storable, label = "level")]
    level: Option<String>,
    #[validate(required, label = "style")]
    style: RasterForm,
}

#[laravel::input]
pub struct RasterForm {
    #[serde(rename = "type")]
    kind: StyleKind,
    min: Option<f64>,
    max: Option<f64>,
    ramp: Option<RampName>,
    hidden: Option<f64>,
    #[validate(max_items(64), label = "classes")]
    classes: Option<Vec<ClassForm>>,
}

#[laravel::input]
pub struct ClassForm {
    #[validate(required, label = "value")]
    value: f64,
    #[validate(required, regex(r"\A#[0-9a-fA-F]{6}\z"), label = "colour")]
    colour: String,
    #[validate(max_length(100), Storable, label = "label")]
    label: Option<String>,
}

#[laravel::input]
pub struct LayerForm {
    #[validate(required, max_length(255), label = "layer")]
    layer: String,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"), label = "colour")]
    colour: Option<String>,
    mode: Option<Mode>,
    by: Option<String>,
    #[validate(max_items(64), label = "steps")]
    stops: Option<Vec<StopForm>>,
    #[validate(label = "label column")]
    label: Option<String>,
    #[validate(max_items(64), distinct, label = "popup columns")]
    popup: Option<Vec<String>>,
}

#[laravel::input]
pub struct StopForm {
    /// Always text: the column's type says what it stands for.
    #[validate(required, max_length(255), Storable, label = "value")]
    value: String,
    #[validate(required, regex(r"\A#[0-9a-fA-F]{6}\z"), label = "colour")]
    colour: String,
    #[validate(max_length(100), Storable, label = "label")]
    label: Option<String>,
}

impl StyleForm {
    /// The style that the form describes, checked against the file it is for.
    pub fn into_style(self, meta: &Meta, colouring: Option<Colouring>) -> laravel::Result<Style> {
        let style = match self.kind {
            StyleKind::Vector => Style::Vector {
                layers: self
                    .layers
                    .unwrap_or_default()
                    .into_iter()
                    .map(LayerForm::into_style)
                    .collect(),
            },
            StyleKind::Series => Style::Series {
                variables: self
                    .variables
                    .unwrap_or_default()
                    .into_iter()
                    .map(|form| {
                        let raster = form.style;
                        let style = match raster_style(
                            raster.kind,
                            raster.min,
                            raster.max,
                            raster.ramp,
                            raster.hidden,
                            raster.classes,
                        ) {
                            Ok(style) => style,
                            Err((_, problem)) => {
                                let problem = series::named(meta, &form.variable, form.level.as_deref(), &problem);
                                invalid!(style => problem);
                            }
                        };

                        Ok(VariableStyle {
                            variable: form.variable,
                            level: form.level,
                            style: Box::new(style),
                        })
                    })
                    .collect::<laravel::Result<_>>()?,
            },
            kind => match raster_style(kind, self.min, self.max, self.ramp, self.hidden, self.classes) {
                Ok(style) => style,
                Err((true, problem)) => invalid!(min => problem),
                Err((false, problem)) => invalid!(style => problem),
            },
        };

        match check(style, meta, colouring) {
            Ok(style) => Ok(style),
            Err(problem) => {
                invalid!(style => problem);
            }
        }
    }
}

fn raster_style(
    kind: StyleKind,
    min: Option<f64>,
    max: Option<f64>,
    ramp: Option<RampName>,
    hidden: Option<f64>,
    classes: Option<Vec<ClassForm>>,
) -> Result<Style, (bool, String)> {
    // The flag says that the problem is with the lowest value, and not with the style as a whole.
    Ok(match kind {
        StyleKind::Ramp => {
            let (Some(min), Some(max)) = (min, max) else {
                return Err((true, lang::get!("Enter the lowest and the highest value.")));
            };
            Style::Ramp {
                min,
                max,
                ramp: ramp.unwrap_or(RampName::Viridis),
                hidden,
            }
        }
        StyleKind::Classes => Style::Classes {
            classes: classes
                .unwrap_or_default()
                .into_iter()
                .map(|class| Class {
                    value: class.value,
                    colour: class.colour.to_ascii_lowercase(),
                    label: class.label,
                })
                .collect(),
        },
        StyleKind::Vector | StyleKind::Series => {
            return Err((false, lang::get!("The style was made for another kind of file.")));
        }
    })
}

impl LayerForm {
    fn into_style(self) -> LayerStyle {
        let mode = self.mode.unwrap_or(Mode::Single);
        let coloured = mode != Mode::Single;

        LayerStyle {
            layer: self.layer,
            colour: self.colour.map(|colour| colour.to_ascii_lowercase()),
            mode,
            by: self.by.filter(|_| coloured),
            stops: self
                .stops
                .filter(|_| coloured)
                .unwrap_or_default()
                .into_iter()
                .map(|stop| Stop {
                    value: Value::String(stop.value),
                    colour: stop.colour.to_ascii_lowercase(),
                    // Not trimmed on the way in, because `layers.*.label` also names the column.
                    label: stop
                        .label
                        .map(|label| label.trim_matches(|c: char| c.is_whitespace() || c == '\0').to_owned())
                        .filter(|label| !label.is_empty()),
                })
                .collect(),
            label: self.label,
            popup: self.popup.unwrap_or_default(),
        }
    }
}

/// A style as far as a file can show it.
pub struct Fitted {
    pub style: Option<Style>,
    /// What had to be left out, in words for the person who edits the style.
    pub dropped: Vec<String>,
}

impl Fitted {
    fn all(style: Style) -> Self {
        Self {
            style: Some(style),
            dropped: Vec::new(),
        }
    }

    pub(super) fn none(reason: String) -> Self {
        Self {
            style: None,
            dropped: vec![reason],
        }
    }
}

/// Checks a style that did not come through `StyleForm`, by the same rules, except that it keeps
/// colours in upper case. Fails with what is wrong, in words.
pub fn check(mut style: Style, meta: &Meta, colouring: Option<Colouring>) -> Result<Style, String> {
    fn has_valid_parts(style: &Style) -> bool {
        let colour = |text: &str| text.strip_prefix('#').and_then(rgb).is_some();
        let label = |text: &Option<String>| text.as_ref().is_none_or(|text| text.chars().count() <= 100);

        match style {
            Style::Ramp { .. } => true,
            Style::Classes { classes } => classes.iter().all(|class| colour(&class.colour) && label(&class.label)),
            Style::Vector { layers } => {
                let names: HashSet<_> = layers.iter().map(|layer| &layer.layer).collect();
                names.len() == layers.len()
                    && layers.iter().all(|layer| {
                        layer.colour.as_deref().is_none_or(colour)
                            && layer.stops.iter().all(|stop| {
                                let is_short = stop.value.as_str().is_none_or(|text| text.chars().count() <= 255);
                                colour(&stop.colour) && label(&stop.label) && is_short
                            })
                            && layer.popup.len() <= MOST
                            && layer.popup.iter().collect::<HashSet<_>>().len() == layer.popup.len()
                    })
            }
            Style::Series { variables } => variables.iter().all(|variable| {
                matches!(*variable.style, Style::Ramp { .. } | Style::Classes { .. })
                    && has_valid_parts(&variable.style)
            }),
        }
    }
    if !has_valid_parts(&style) {
        return Err(lang::get!("The style cannot be read."));
    }
    if let Style::Vector { layers } = &mut style {
        for layer in layers.iter_mut().filter(|layer| layer.mode == Mode::Single) {
            // Nothing reads or checks them in this mode.
            (layer.by, layer.stops) = (None, Vec::new());
        }
    }

    match fit(style, meta, colouring) {
        Fitted {
            style: Some(style),
            dropped,
        } if dropped.is_empty() => Ok(style),
        Fitted { dropped, .. } => Err(dropped.join(" ")),
    }
}

/// Keeps what the file can show of a style, which may have been made for an earlier file.
/// Without `colouring`, a raster is not asked which colours it can take.
pub fn fit(style: Style, meta: &Meta, colouring: Option<Colouring>) -> Fitted {
    if let Meta::Raster(RasterMeta {
        series: Some(series), ..
    }) = meta
    {
        return series::fit_series(style, series, meta, colouring);
    }

    fit_one(style, meta, colouring)
}

pub(super) fn fit_one(style: Style, meta: &Meta, colouring: Option<Colouring>) -> Fitted {
    match (style, meta) {
        (Style::Ramp { min, max, ramp, hidden }, Meta::Raster(_)) => {
            if colouring.is_some_and(|colouring| !colouring.range) {
                Fitted::none(lang::get!(
                    "This file has colours of its own, so it takes no value range."
                ))
            } else if !(min.is_finite() && max.is_finite() && min < max) {
                Fitted::none(lang::get!("The lowest value must be below the highest."))
            } else if hidden.is_some_and(|hidden| !hidden.is_finite()) {
                Fitted::none(lang::get!("Enter a number for the hidden value."))
            } else {
                Fitted::all(Style::Ramp { min, max, ramp, hidden })
            }
        }
        (Style::Classes { classes }, Meta::Raster(raster)) => {
            let mut values = HashSet::new();
            // The facts tell a colour image even when its file cannot be asked.
            if raster.source.bands >= 3 || colouring.is_some_and(|colouring| !colouring.classes) {
                Fitted::none(lang::get!(
                    "This file has several bands, so it has no classes to colour."
                ))
            } else if classes.is_empty() || classes.len() > MOST {
                Fitted::none(lang::get!("Enter between 1 and 64 classes."))
            } else if !classes
                .iter()
                // Adding zero makes -0 the same as 0.
                .all(|class| class.value.is_finite() && values.insert((class.value + 0.0).to_bits()))
            {
                Fitted::none(lang::get!("Each class needs a number of its own."))
            } else {
                Fitted::all(Style::Classes { classes })
            }
        }
        (Style::Vector { layers }, Meta::Vector(vector)) => {
            let mut dropped = Vec::new();
            let layers = layers
                .into_iter()
                .take(MOST_LAYERS)
                .filter_map(|style| {
                    let Some(layer) = vector.layers.iter().find(|layer| layer.name == style.layer) else {
                        dropped.push(lang::get!("The file has no layer “:layer”.", layer = style.layer));
                        return None;
                    };
                    Some(fit_layer(style, layer, &mut dropped))
                })
                .collect();

            Fitted {
                style: Some(Style::Vector { layers }),
                dropped,
            }
        }
        _ => Fitted::none(lang::get!("The style was made for another kind of file.")),
    }
}

fn fit_layer(mut style: LayerStyle, layer: &Layer, dropped: &mut Vec<String>) -> LayerStyle {
    let kind_of = |name: &str| {
        layer
            .fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.kind)
    };
    let lacks = |column: &str| {
        lang::get!(
            "Layer “:layer” has no column “:column”.",
            layer = layer.name,
            column = column
        )
    };

    if style.mode != Mode::Single {
        let coloured = match style.by.as_deref().map(|by| (by, kind_of(by))) {
            None => Err(lang::get!(
                "Choose the column that colours layer “:layer”.",
                layer = layer.name
            )),
            Some((by, None)) => Err(lacks(by)),
            Some((by, Some(kind))) => stops(std::mem::take(&mut style.stops), style.mode, kind).map_err(|problem| {
                lang::get!(
                    "Column “:column” of layer “:layer”: :problem",
                    column = by,
                    layer = layer.name,
                    problem = problem
                )
            }),
        };
        match coloured {
            Ok(stops) => style.stops = stops,
            Err(problem) => {
                dropped.push(problem);
                (style.mode, style.by, style.stops) = (Mode::Single, None, Vec::new());
            }
        }
    }
    if let Some(label) = style.label.take() {
        if kind_of(&label).is_some() {
            style.label = Some(label);
        } else {
            dropped.push(lacks(&label));
        }
    }
    style.popup.retain(|column| {
        let found = kind_of(column).is_some();
        if !found {
            dropped.push(lacks(column));
        }
        found
    });

    style
}

/// The stops with values of the column's type, and in rising order if they are steps.
fn stops(stops: Vec<Stop>, mode: Mode, kind: FieldType) -> Result<Vec<Stop>, String> {
    if mode == Mode::Steps && kind != FieldType::Number {
        return Err(lang::get!("steps need a column of numbers."));
    }
    if stops.is_empty() || stops.len() > MOST {
        return Err(lang::get!("enter between 1 and 64 values."));
    }

    let mut seen = HashSet::new();
    let mut typed = Vec::with_capacity(stops.len());
    for mut stop in stops {
        let text = match &stop.value {
            Value::String(text) => text.clone(),
            // `20` and not `20.0`, for a column that holds its numbers as text now.
            other => other
                .as_f64()
                .map_or_else(|| other.to_string(), |number| number.to_string()),
        };
        stop.value = match kind {
            FieldType::String => Value::String(text),
            FieldType::Boolean => Value::Bool(text.parse().map_err(|_| lang::get!("a value must be true or false."))?),
            FieldType::Number => {
                let number: f64 = text.parse().map_err(|_| lang::get!("a value is not a number."))?;
                if !number.is_finite() {
                    return Err(lang::get!("a value is not a number."));
                }
                json!(number + 0.0)
            }
        };
        if !seen.insert(stop.value.to_string()) {
            return Err(lang::get!("each value may appear once."));
        }
        typed.push(stop);
    }
    if mode == Mode::Steps {
        typed.sort_by(|a, b| {
            a.value
                .as_f64()
                .unwrap_or_default()
                .total_cmp(&b.value.as_f64().unwrap_or_default())
        });
    }

    Ok(typed)
}

/// What `of` finds. A style that cannot be read only goes to the log, because a picture without it still shows the data.
pub async fn readable(version: &DatasetVersion) -> Option<(Style, bool)> {
    of(version).await.map_err(laravel::report).ok().flatten()
}

/// What `readable` finds, as far as the file can show it, and whether it is the version's own.
pub async fn fitted(version: &DatasetVersion, meta: &Meta, colouring: Option<Colouring>) -> (Fitted, bool) {
    match readable(version).await {
        Some((style, own)) => (fit(style, meta, colouring), own),
        None => (
            Fitted {
                style: None,
                dropped: Vec::new(),
            },
            false,
        ),
    }
}

/// The style that a version is shown with, and whether it is its own. A version without one takes
/// that of the newest earlier version that has one and is shown, so that a corrected file keeps its
/// look. A style of a later or unshown version never counts. Without any, a raster is drawn in the
/// classes that its file brings along, if it has some.
pub async fn of(version: &DatasetVersion) -> laravel::Result<Option<(Style, bool)>> {
    if let Some(saved) = VersionStyle::query()
        .filter(VersionStyle::version_id.eq(version.id))
        .first()
        .await?
    {
        return Ok(Some((serde_json::from_value(saved.style)?, true)));
    }

    let earlier: Vec<Uuid> = DatasetVersion::query()
        .filter(
            DatasetVersion::dataset_id.eq(version.dataset_id)
                & DatasetVersion::shown()
                // What was written for a withdrawn version reaches no viewer through a later one.
                & DatasetVersion::withdrawn_at.is_null()
                & DatasetVersion::number.lt(version.number),
        )
        .order_by(DatasetVersion::number.desc())
        .get()
        .await?
        .iter()
        .map(|version| version.id)
        .collect();
    let mut saved = VersionStyle::query()
        .filter(VersionStyle::version_id.is_in(earlier.clone()))
        .get()
        .await?;
    saved.sort_by_key(|saved| earlier.iter().position(|id| *id == saved.version_id));

    match saved.into_iter().next() {
        Some(saved) => Ok(Some((serde_json::from_value(saved.style)?, false))),
        None => Ok(of_file(version).map(|style| (style, false))),
    }
}

/// The classes that the converter found in the file, if they make a style that could be saved.
fn of_file(version: &DatasetVersion) -> Option<Style> {
    // The rest of the page does not need them.
    let meta = Meta::of(version).ok()?;
    let Meta::Raster(raster) = &meta else {
        return None;
    };
    let classes = raster.classes.clone();
    if classes.is_empty() {
        return None;
    }

    check(Style::Classes { classes }, &meta, None).ok()
}

/// Stores a checked style. The right to edit counts at this moment: checking a style can take a while.
pub async fn save(visitor: &Visitor, version: &DatasetVersion, style: &Style, by: u64) -> laravel::Result<()> {
    let style = serde_json::to_value(style)?;
    let saved = db::transaction(async |_| {
        Dataset::locked_or_404(version.dataset_id, Dataset::edited_by(visitor)).await?;
        // One statement, so that saving twice at once does not fail.
        VersionStyle::upsert(
            [laravel::model::row!(VersionStyle {
                version_id: version.id,
                style: style,
                updated_by: by,
            })],
            [VersionStyle::version_id],
            (VersionStyle::style, VersionStyle::updated_by),
        )
        .await
    })
    .await;
    deletions::gone_is_404(saved)?;

    Ok(())
}

pub async fn forget(visitor: &Visitor, version: &DatasetVersion) -> laravel::Result<()> {
    db::transaction(async |_| {
        Dataset::locked_or_404(version.dataset_id, Dataset::edited_by(visitor)).await?;
        VersionStyle::query()
            .filter(VersionStyle::version_id.eq(version.id))
            .delete()
            .await
    })
    .await?;

    Ok(())
}

/// The colours of a raster as the map first shows it. `style` is what `fit` has kept.
pub fn raster(style: Option<&Style>, meta: &RasterMeta) -> geotrove_tiles::Style {
    let style = first(style, meta);
    let mut drawn = geotrove_tiles::Style {
        min: meta.min,
        max: meta.max,
        ramp: Ramp::default(),
        classes: Vec::new(),
        hidden: None,
    };
    match style {
        Some(Style::Ramp { min, max, ramp, hidden }) => {
            (drawn.min, drawn.max, drawn.ramp, drawn.hidden) = (*min, *max, (*ramp).into(), *hidden);
        }
        Some(Style::Classes { classes }) => {
            drawn.classes = classes
                .iter()
                .filter_map(|class| {
                    Some(geotrove_tiles::Class {
                        value: class.value,
                        colour: rgb(class.colour.strip_prefix('#')?)?,
                    })
                })
                .collect();
        }
        Some(Style::Vector { .. } | Style::Series { .. }) | None => {}
    }

    drawn
}

/// Red, green and blue from six hex digits and nothing else, such as a sign, which `from_str_radix` would take.
pub fn rgb(digits: &str) -> Option<[u8; 3]> {
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();

    Some([red, green, blue])
}
