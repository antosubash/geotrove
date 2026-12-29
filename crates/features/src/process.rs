//! Answers one request for shapes in a process of its own, as `geotrove_tables` does for questions, and for the same
//! reason: a program that broke out of its limits in the converter could have written the files.
//!
//! The process needs two files, the features and the attribute table, which has the names of the columns. The server
//! gives them as if they were one, the table first.

use std::io;
use std::process::ExitCode;

use geotrove_tables::{Input, Line, Table, in_limited_process, limit_time, say};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{BoundingBox, Feature, FeatureError, Features};

/// How much of an answer goes in one line. Escaping makes it at most six times as long.
const PIECE: usize = 256 << 10;

/// The first line of the input.
#[derive(Debug, Serialize, Deserialize)]
pub struct Task {
    /// The process ends itself after so much work, should nobody else do it.
    pub seconds: u64,
    /// The sizes of the two files.
    pub table: u64,
    pub features: u64,
    pub asked: Asked,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asked {
    /// Shapes from `position` on, in the box if there is one.
    Page {
        area: Option<BoundingBox>,
        position: u64,
        limit: usize,
    },
    /// The shape at one position.
    One { position: u64 },
}

/// What the process does. It answers with GeoJSON features in pieces, those of a page separated by commas, and then
/// with `{"next": …, "returned": …}`.
pub fn answer_features() -> ExitCode {
    in_limited_process(|first| {
        let Ok(task) = serde_json::from_str::<Task>(first) else {
            return say(&Line::Failed("the task cannot be read".to_owned()));
        };
        limit_time(task.seconds)?;

        match answer(&task) {
            Ok(end) => say(&Line::Answer(end)),
            Err(error) => say(&Line::Failed(error)),
        }
    })
}

fn answer(task: &Task) -> Result<Value, String> {
    let failed = |error: FeatureError| error.to_string();
    let table = Table::open(Input::part(0, task.table)).map_err(|error| error.to_string())?;
    let names = table.value_names();
    let mut features = Features::open(Input::part(task.table, task.features)).map_err(failed)?;
    let (found, next) = match task.asked {
        Asked::Page { area, position, limit } => {
            let page = match area {
                Some(area) => features.in_box(area, position, limit),
                None => features.all(position, limit),
            }
            .map_err(failed)?;
            (page.features, page.next)
        }
        Asked::One { position } => (features.at(position).map_err(failed)?.into_iter().collect(), None),
    };
    let returned = found.len();
    for (number, feature) in found.into_iter().enumerate() {
        let mut text = if number == 0 { String::new() } else { ",".to_owned() };
        text.push_str(&geojson(feature, &names)?);
        send(&text).map_err(|error| error.to_string())?;
    }
    Ok(json!({ "next": next, "returned": returned }))
}

fn geojson(feature: Feature, names: &[String]) -> Result<String, String> {
    if feature.values.len() != names.len() {
        return Err("the features have other columns than the table".to_owned());
    }
    let properties: Map<String, Value> = names.iter().cloned().zip(feature.values).collect();
    let feature = json!({
        "type": "Feature",
        "id": feature.row,
        "geometry": feature.geometry,
        "properties": properties,
    });
    Ok(feature.to_string())
}

fn send(mut text: &str) -> io::Result<()> {
    while !text.is_empty() {
        let mut end = text.len().min(PIECE);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let (piece, rest) = text.split_at(end);
        say(&Line::Piece(piece.to_owned()))?;
        text = rest;
    }
    Ok(())
}
