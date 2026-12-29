//! What the editor of a map offers where a dataset has a newer version than a layer shows.

use std::collections::{BTreeMap, BTreeSet};

use laravel::container::Inject;
use laravel::lang;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::models::meta::{Series, Variable};
use crate::models::presentation::{Content, MapLayer};
use crate::models::{DatasetVersion, Kind, Meta};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::presentations;
use crate::services::styles::{self, Fitted};
use crate::services::tiles::{MapFile, Tiles};

/// By layer: the newest version that everyone who has the dataset gets, what the layer would show of it, and what it
/// would lose. Only for datasets that this visitor may open.
pub async fn offers(
    visitor: &Visitor,
    content: &Content,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<BTreeMap<String, Value>> {
    let mut offers = BTreeMap::new();
    let named: BTreeSet<Uuid> = content.layers.iter().map(|layer| layer.version_id).collect();
    if named.is_empty() {
        return Ok(offers);
    }
    // Also versions that the author can no longer open: a newer one of their dataset may still be theirs to use.
    let shown = DatasetVersion::query()
        .filter(DatasetVersion::id.is_in(named))
        .get()
        .await?;
    let theirs = DatasetVersion::dataset_id.is_in(shown.iter().map(|version| version.dataset_id));
    let newest = DatasetVersion::query()
        .with(DatasetVersion::dataset)
        .filter(theirs & DatasetVersion::shown() & DatasetVersion::usable_by(visitor))
        .order_by(DatasetVersion::number.desc())
        .get()
        .await?;

    for layer in &content.layers {
        let Some(old) = shown.iter().find(|version| version.id == layer.version_id) else {
            continue;
        };
        let Some(new) = newest.iter().find(|version| version.dataset_id == old.dataset_id) else {
            continue;
        };
        if new.number <= old.number || new.kind == Kind::Images || new.withdrawn_at.is_some() {
            continue;
        }
        let (take, left_out, steps) = carried(layer, &Meta::of(old)?, new, tiles, files).await?;
        offers.insert(
            layer.id.clone(),
            json!({
                "from": old.id,
                "source": presentations::source(new, &new.dataset),
                "take": take,
                "steps": steps,
                "left_out": left_out,
            }),
        );
    }

    Ok(offers)
}

/// What a layer keeps on another file, what it cannot, and how many time steps its map has there.
async fn carried(
    layer: &MapLayer,
    old: &Meta,
    new: &DatasetVersion,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<(Value, Vec<String>, usize)> {
    let meta = Meta::of(new)?;
    let mut left_out = Vec::new();
    let (mut variable, mut step, mut steps) = (0, 0, 1);
    if let (Some(before), Some(after)) = (series_of(old), series_of(&meta)) {
        // By name, because a corrected file may list its variables in another order.
        let chosen = before.variables.get(layer.variable);
        let same =
            |one: &Variable| chosen.is_some_and(|chosen| (&one.name, &one.level) == (&chosen.name, &chosen.level));
        match after.variables.iter().position(same) {
            Some(found) => variable = found,
            None => left_out.extend(
                chosen.map(|chosen| lang::get!("The new version has no variable “:variable”.", variable = chosen.name)),
            ),
        }
        let times = &after.variables[variable].times;
        steps = times.len().max(1);
        let time = chosen.and_then(|chosen| chosen.times.get(layer.step)?.as_deref());
        match time.and_then(|time| times.iter().position(|one| one.as_deref() == Some(time))) {
            Some(found) => step = found,
            None => left_out.extend(time.map(|time| lang::get!("The new version has no map for :time.", time = time))),
        }
    } else if let Some(after) = series_of(&meta) {
        steps = after.variables[0].times.len().max(1);
    }

    let off: Vec<&String> = match &meta {
        Meta::Vector(vector) => layer
            .off
            .iter()
            .filter(|name| vector.layers.iter().any(|layer| layer.name == **name))
            .collect(),
        Meta::Raster(_) => Vec::new(),
    };
    let style = match &layer.style {
        Some(style) => {
            let colouring = match &meta {
                Meta::Raster(_) => Some(tiles.colouring(files.clone(), &MapFile::first(new)?).await?),
                Meta::Vector(_) => None,
            };
            let Fitted { style, dropped } = styles::fit(style.clone(), &meta, colouring);
            left_out.extend(dropped);
            style
        }
        None => None,
    };

    Ok((
        json!({ "version_id": new.id, "style": style, "variable": variable, "step": step, "off": off }),
        left_out,
        steps,
    ))
}

fn series_of(meta: &Meta) -> Option<&Series> {
    match meta {
        Meta::Raster(raster) => raster.series.as_ref().filter(|series| !series.variables.is_empty()),
        Meta::Vector(_) => None,
    }
}
