//! The styles of a NetCDF file, one for each variable.

use std::collections::HashSet;

use laravel::lang;

use crate::models::meta::{RasterMeta, Series};
use crate::models::{Meta, Style, VariableStyle};
use crate::services::styles::{Fitted, fit_one};
use crate::services::tiles::Colouring;

/// As many as a file can have maps.
const MOST_VARIABLES: usize = 1000;

/// A problem with a style, with the variable that has it, which need not be the one on the screen. It is called as in
/// the list of the page, by its title, which names its level too.
pub fn named(meta: &Meta, variable: &str, level: Option<&str>, problem: &str) -> String {
    let series = match meta {
        Meta::Raster(raster) => raster.series.as_ref(),
        Meta::Vector(_) | Meta::Table(_) => None,
    };
    let title = series
        .and_then(|series| {
            series
                .variables
                .iter()
                .find(|known| known.name == variable && known.level.as_deref() == level)
        })
        .map_or(variable, |known| known.title.as_str());

    format!("{title}: {problem}")
}

/// Each variable's style is fitted on its own. A style for a file with one map is taken for the first variable.
pub fn fit_series(style: Style, series: &Series, meta: &Meta, colouring: Option<Colouring>) -> Fitted {
    let styles = match style {
        Style::Series { variables } => variables,
        Style::Ramp { .. } | Style::Classes { .. } => series
            .variables
            .first()
            .map(|first| VariableStyle {
                variable: first.name.clone(),
                level: first.level.clone(),
                style: Box::new(style),
            })
            .into_iter()
            .collect(),
        Style::Vector { .. } => return Fitted::none(lang::get!("The style was made for another kind of file.")),
    };
    let mut dropped = Vec::new();
    let mut seen = HashSet::new();
    let variables = styles
        .into_iter()
        .take(MOST_VARIABLES)
        .filter_map(|entry| {
            let known = series
                .variables
                .iter()
                .any(|variable| variable.name == entry.variable && variable.level == entry.level);
            if !known {
                dropped.push(lang::get!(
                    "The file has no variable “:variable”.",
                    variable = entry.variable
                ));
                return None;
            }
            if !seen.insert((entry.variable.clone(), entry.level.clone())) {
                dropped.push(lang::get!(
                    "The variable “:variable” has two styles.",
                    variable = entry.variable
                ));
                return None;
            }
            let fitted = fit_one(*entry.style, meta, colouring);
            let level = entry.level.as_deref();
            dropped.extend(
                fitted
                    .dropped
                    .iter()
                    .map(|problem| named(meta, &entry.variable, level, problem)),
            );
            Some(VariableStyle {
                variable: entry.variable,
                level: entry.level,
                style: Box::new(fitted.style?),
            })
        })
        .collect();

    Fitted {
        style: Some(Style::Series { variables }),
        dropped,
    }
}

/// The style of the first map of a raster.
pub fn first<'a>(style: Option<&'a Style>, meta: &RasterMeta) -> Option<&'a Style> {
    let Some(Style::Series { variables }) = style else {
        return style;
    };
    let first = meta.series.as_ref()?.variables.first()?;

    variables
        .iter()
        .find(|entry| entry.variable == first.name && entry.level == first.level)
        .map(|entry| &*entry.style)
}
