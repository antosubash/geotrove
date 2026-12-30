//! What the editor of a map offers where a dataset has a newer version than a layer shows.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use futures_util::future::join_all;
use laravel::container::Inject;
use laravel::lang;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::models::meta::{Series, Variable};
use crate::models::presentation::{Content, MapLayer};
use crate::models::{DatasetVersion, Kind, Meta};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::styles::{self, Fitted};
use crate::services::tiles::Tiles;
use crate::services::{map, presentations};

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

    // At once, because each raster can make the page wait for its file.
    let carried = join_all(content.layers.iter().map(|layer| {
        let pair = shown
            .iter()
            .find(|version| version.id == layer.version_id)
            .and_then(|old| {
                let new = newest.iter().find(|version| version.dataset_id == old.dataset_id)?;

                (new.number > old.number && new.withdrawn_at.is_none()).then_some((old, new))
            });

        async move {
            let Some((old, new)) = pair else {
                return Ok::<_, laravel::Error>(None);
            };
            // A map cannot draw a version without places. Its author is told, or the layer would stay behind without a word.
            if new.kind == Kind::Table {
                let offer = json!({ "from": old.id, "no_map": new.number });

                return Ok(Some((layer.id.clone(), offer)));
            }
            let carried = carried(layer, &Meta::of(old)?, new, tiles, files).await?;

            Ok(carried.map(|(take, left_out, steps)| {
                let offer = json!({
                    "from": old.id,
                    "source": presentations::source(new, &new.dataset),
                    "take": take,
                    "steps": steps,
                    "left_out": left_out,
                });

                (layer.id.clone(), offer)
            }))
        }
    }));
    for offer in carried.await {
        offers.extend(offer?);
    }

    Ok(offers)
}

/// What a layer keeps on another file, what it cannot, and how many time steps its map has there. Nothing if the layer
/// has colours of its own and the file cannot be read now, because which colours it takes is in the file.
async fn carried(
    layer: &MapLayer,
    old: &Meta,
    new: &DatasetVersion,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<Option<(Value, Vec<String>, usize)>> {
    let meta = Meta::of(new)?;
    let no_variable = |name: &str| lang::get!("The new version has no variable “:variable”.", variable = name);
    let mut left_out = Vec::new();
    let (mut variable, mut step, mut steps) = (0, 0, 1);
    if let (Some(before), Some(after)) = (series_of(old), series_of(&meta)) {
        // By name, because a corrected file may list its variables in another order.
        let chosen = before.variables.get(layer.variable);
        let same =
            |one: &Variable| chosen.is_some_and(|chosen| (&one.name, &one.level) == (&chosen.name, &chosen.level));
        match after.variables.iter().position(same) {
            Some(found) => variable = found,
            None => left_out.extend(chosen.map(|chosen| no_variable(&chosen.name))),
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
    } else if let Some(before) = series_of(old) {
        left_out.extend(
            before
                .variables
                .get(layer.variable)
                .map(|chosen| no_variable(&chosen.name)),
        );
    }

    let (off, gone): (Vec<&String>, Vec<&String>) = layer.off.iter().partition(|name| match &meta {
        Meta::Vector(vector) => vector.layers.iter().any(|layer| layer.name == **name),
        Meta::Raster(_) | Meta::Table(_) => false,
    });
    left_out.extend(
        gone.iter()
            .map(|name| lang::get!("The file has no layer “:layer”.", layer = name)),
    );
    let style = match &layer.style {
        Some(style) => {
            let colouring = match &meta {
                Meta::Raster(_) => match map::colouring(tiles, files.clone(), new).await {
                    Some(colouring) => Some(colouring),
                    None => return Ok(None),
                },
                Meta::Vector(_) | Meta::Table(_) => None,
            };
            let Fitted { style, dropped } = styles::fit(style.clone(), &meta, colouring);
            left_out.extend(dropped);
            style
        }
        None => None,
    };
    // A style can name a gone column or layer more than once.
    let mut said = HashSet::new();
    left_out.retain(|note| said.insert(note.clone()));

    Ok(Some((
        json!({ "version_id": new.id, "style": style, "variable": variable, "step": step, "off": off }),
        left_out,
        steps,
    )))
}

fn series_of(meta: &Meta) -> Option<&Series> {
    match meta {
        Meta::Raster(raster) => raster.series.as_ref().filter(|series| !series.variables.is_empty()),
        Meta::Vector(_) | Meta::Table(_) => None,
    }
}
