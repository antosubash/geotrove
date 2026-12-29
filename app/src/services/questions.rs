//! Answers questions about the values in a dataset. It does not check access: ask only after the policy has allowed it.

use std::ops::Range;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use geotrove_tables::{Line, Question, Task};
use laravel::auth::Auth;
use laravel::container::{Inject, singleton};
use laravel::feature;
use laravel::lang;
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use laravel::validation::{InvalidInput, ValidationError};
use serde::Deserialize;
use serde_json::{Number, Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Semaphore;
use tokio::time::{Instant, timeout, timeout_at};

use crate::models::meta::MapAt;
use crate::models::{DatasetVersion, Kind, Meta, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::tiles::MapFile;
use crate::services::tiles::{Place, Tiles};
use crate::services::turns::{Turns, attempt_in_turn};
use crate::settings;

/// The argument with which the server's own program answers one question and ends. `geotrove_tables` says why that
/// takes a process.
pub const ANSWER_QUESTION: &str = "answer-question";

/// The server's program, for tests, which run in a program of their own.
pub static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

/// An answer has at most 500 groups with 13 short values, but the names of columns may be long.
const LONGEST_LINE: u64 = 8 << 20;

/// Each question may take one processor, and memory up to `geotrove_tables::MOST_MEMORY`.
const AT_ONCE: usize = 2;

pub struct Questions {
    places: Semaphore,
    /// Each person has one question answered at a time, so that the questions of one leave a place for others. Published
    /// charts have turns of their own, or an author's questions would hold up the readers of their charts.
    turns: Turns,
}

#[singleton]
async fn questions() -> laravel::Result<Questions> {
    Ok(Questions {
        places: Semaphore::new(AT_ONCE),
        turns: Turns::default(),
    })
}

/// How long an answer may take.
pub async fn seconds() -> laravel::Result<u64> {
    let seconds = feature::value(settings::question_seconds).await?;

    Ok(seconds.unwrap_or(settings::QUESTION_SECONDS).get().into())
}

/// The body of a question to the API about one place.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceAsked {
    longitude: f64,
    latitude: f64,
    #[serde(default)]
    variable: usize,
    #[serde(default)]
    step: usize,
}

impl PlaceAsked {
    pub fn parts(self) -> (Place, MapAt) {
        let place = Place {
            longitude: self.longitude,
            latitude: self.latitude,
        };
        let at = MapAt {
            variable: self.variable,
            step: self.step,
        };

        (place, at)
    }
}

/// The values of a raster at a place, as they stand in an answer.
pub async fn values(
    files: Inject<LargeFiles>,
    version: &DatasetVersion,
    place: Place,
    at: MapAt,
) -> laravel::Result<Value> {
    let mut wrong = InvalidInput::new();
    if !(-180.0..=180.0).contains(&place.longitude) {
        wrong.add("longitude", lang::get!("The longitude has to be between -180 and 180."));
    }
    if !(-90.0..=90.0).contains(&place.latitude) {
        wrong.add("latitude", lang::get!("The latitude has to be between -90 and 90."));
    }
    if !wrong.is_empty() {
        return Err(ValidationError::Invalid(wrong).into());
    }
    let (Kind::Raster, Meta::Raster(raster)) = (version.kind, Meta::of(version)?) else {
        return Err(laravel::abort_with(
            422,
            lang::get!("Only rasters have a value at each place."),
        ));
    };

    let map = MapFile::of(version, &raster, at).ok_or_else(|| laravel::abort(404))?;
    let tiles = laravel::resolve::<Tiles>().await?;
    let seconds = seconds().await?;
    let values = timeout(Duration::from_secs(seconds), tiles.values(files, &map, place))
        .await
        .map_err(|_| {
            laravel::abort_with(
                422,
                lang::choice!(
                    seconds,
                    "The answer takes longer than :count second.",
                    "The answer takes longer than :count seconds."
                ),
            )
        })??;

    let mut answer = json!({
        "inside": values.is_some(),
        "values": values.unwrap_or_default().into_iter().map(shown).collect::<Vec<_>>(),
        "bands": raster.source.bands,
    });
    // A value of one map among many means nothing without saying which.
    let variable = raster
        .series
        .as_ref()
        .and_then(|series| series.variables.get(at.variable));
    if let Some(variable) = variable {
        answer["variable"] = json!(variable.name);
        answer["title"] = json!(variable.title);
        answer["level"] = json!(variable.level);
        answer["unit"] = json!(variable.unit);
        answer["time"] = json!(variable.times.get(at.step));
    }

    Ok(answer)
}

/// Counts a question that came through a page or the API, for its token, its account or, for guests, its network.
pub async fn count_from(auth: &Auth<User>, request: &Request) -> laravel::Result<()> {
    count(&asker(auth, request).await?).await
}

/// Who asks: a token, an account or, for guests, a network.
pub async fn asker(auth: &Auth<User>, request: &Request) -> laravel::Result<String> {
    let visitor = Visitor::of(auth).await?;
    // An account that is not confirmed is a guest, or anyone could raise the limit by making more.
    let asker = match (visitor.token_id(), visitor.account()) {
        (Some(token), _) => format!("token:{token}"),
        (None, Some(account)) => format!("account:{}", account.id),
        (None, None) => format!("network:{}", request.ip_network()),
    };

    Ok(asker)
}

/// Whose turn a question takes: that of the account, whatever token it uses, or else of `guest`, such as its network.
pub fn person(visitor: &Visitor, guest: &str) -> String {
    visitor
        .account()
        .map_or_else(|| format!("guest:{guest}"), |account| format!("account:{}", account.id))
}

/// Counts a question of `asker`, and refuses it if there were too many in the last minute.
pub async fn count(asker: &str) -> laravel::Result<()> {
    let limit = feature::value(settings::questions_per_minute).await?;
    let limit = Limit::per_minute(limit.unwrap_or(settings::QUESTIONS_PER_MINUTE).get());
    attempt_in_turn(&format!("questions:{asker}"), limit).await?;

    Ok(())
}

impl Questions {
    /// The rows or groups that `geotrove_tables` finds, as JSON. Questions of the same `person` wait for each other.
    /// Only charts pass none: they never take all places.
    pub async fn answer(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        person: Option<&str>,
        question: Question,
    ) -> laravel::Result<Value> {
        let key = version.table_key(layer_of(version, question.layer())?);
        let seconds = seconds().await?;
        let limit = Duration::from_secs(seconds);
        let deadline = Instant::now() + limit;
        // First the turn, or someone's second question would hold a place while it waits.
        let _turn =
            match person {
                Some(person) => Some(timeout_at(deadline, self.turns.take(person)).await.map_err(|_| {
                    laravel::abort_with(429, lang::get!("Wait until your other question is answered."))
                })?),
                None => None,
            };
        let place = timeout_at(deadline, self.places.acquire()).await.map_err(|_| busy())?;

        // Counted from here, or a question that had to wait would seem to take too long. Giving up also ends the
        // process, so the place is free for the next question.
        let last = timeout(limit, ask(&files, &key, seconds, question)).await;
        drop(place);

        match last {
            Err(_) => Err(laravel::abort_with(
                422,
                lang::choice!(
                    seconds,
                    "The answer takes longer than :count second. Ask about fewer columns, or download the file.",
                    "The answer takes longer than :count seconds. Ask about fewer columns, or download the file."
                ),
            )),
            Ok(Ok(Some(Line::Answer(answer)))) => Ok(answer),
            Ok(Ok(Some(Line::Refused { field, message }))) => Err(invalid(&field, message)),
            Ok(Ok(Some(Line::Failed(error)))) => Err(laravel::Error::msg(format!(
                "the table of version {}: {error}",
                version.id
            ))),
            Ok(Ok(Some(Line::Read(_) | Line::Piece(_)) | None)) => {
                laravel::report(laravel::Error::msg(format!(
                    "the table of version {} took too much memory, or stopped the program that reads it",
                    version.id
                )));
                Err(laravel::abort_with(
                    422,
                    lang::get!("Answering this takes too much memory. Ask about other columns, or download the file."),
                ))
            }
            Ok(Err(error)) => Err(error),
        }
    }
}

pub fn busy() -> laravel::Error {
    laravel::abort_with(
        429,
        lang::get!("Geotrove is busy with other questions. Try again in a minute."),
    )
}

/// Gives the last line of the process. There is none if it broke off.
async fn ask(files: &LargeFiles, key: &str, seconds: u64, question: Question) -> laravel::Result<Option<Line>> {
    match Asking::start(files, key, seconds, question).await? {
        Some(mut asking) => asking.next(files).await,
        None => Ok(None),
    }
}

/// The process that answers one question. It ends when this is dropped.
pub struct Asking {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    /// The files that the process reads, which it sees as one, and their sizes.
    files: Vec<(String, u64)>,
    _process: Child,
}

impl Asking {
    /// Starts the process and gives it the question. There is none if it broke off at once.
    pub async fn start(
        files: &LargeFiles,
        key: &str,
        seconds: u64,
        question: Question,
    ) -> laravel::Result<Option<Self>> {
        let size = size_of(files, key).await?;
        let task = serde_json::to_vec(&Task {
            size,
            seconds,
            question,
        })?;

        Self::spawn(ANSWER_QUESTION, vec![(key.to_owned(), size)], task).await
    }

    /// Starts the server's program with an argument that says what to answer, and gives it the task, which is one
    /// line of JSON.
    pub async fn spawn(argument: &str, files: Vec<(String, u64)>, mut task: Vec<u8>) -> laravel::Result<Option<Self>> {
        let program = match PROGRAM.get() {
            Some(program) => program.clone(),
            None => std::env::current_exe()?,
        };
        let mut process = Command::new(program)
            .arg(argument)
            .env_clear()
            // mimalloc otherwise reserves a gigabyte at the start. That is more than the process may have, and what it
            // takes from there later is not counted.
            .env("MIMALLOC_DISALLOW_ARENA_ALLOC", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let (Some(mut input), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
            return Err(laravel::Error::msg("a process without its input or output"));
        };

        task.push(b'\n');
        if input.write_all(&task).await.is_err() {
            return Ok(None);
        }

        Ok(Some(Self {
            input,
            output: BufReader::new(output),
            files,
            _process: process,
        }))
    }

    /// The next line that is for whoever asked, after giving the process the parts of the table that it asks for.
    /// There is none if the process broke off.
    pub async fn next(&mut self, files: &LargeFiles) -> laravel::Result<Option<Line>> {
        loop {
            let mut line = Vec::new();
            (&mut self.output)
                .take(LONGEST_LINE)
                .read_until(b'\n', &mut line)
                .await?;
            if line.pop() != Some(b'\n') {
                return Ok(None);
            }
            let range = match serde_json::from_slice(&line)? {
                Line::Read(range) => range,
                line => return Ok(Some(line)),
            };
            let (key, range) = self.within(range)?;
            let mut part = files.read(key, range).await?;
            while let Some(bytes) = part.next().await {
                if self.input.write_all(&bytes?).await.is_err() {
                    return Ok(None);
                }
            }
        }
    }

    /// The file that holds a range, and the range in it.
    fn within(&self, range: Range<u64>) -> laravel::Result<(&str, Range<u64>)> {
        let mut start = 0;
        for (key, size) in &self.files {
            if range.start >= start && range.start < range.end && range.end <= start + size {
                return Ok((key, range.start - start..range.end - start));
            }
            start += size;
        }
        Err(laravel::Error::msg("a part that is not in the file was asked for"))
    }
}

/// The size of a file that the converter wrote.
pub async fn size_of(files: &LargeFiles, key: &str) -> laravel::Result<u64> {
    let size = files.size(key).await?;
    size.ok_or_else(|| laravel::Error::msg(format!("the file {key} is missing in storage")))
}

fn invalid(field: &str, message: String) -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add(field, message);

    ValidationError::Invalid(errors).into()
}

/// The names of the layers that have a table.
pub fn layers(version: &DatasetVersion) -> laravel::Result<Vec<String>> {
    if version.kind != Kind::Vector {
        return Err(laravel::abort_with(
            422,
            lang::get!("Only vector data has rows to ask about."),
        ));
    }
    let Meta::Vector(meta) = Meta::of(version)? else {
        return Err(laravel::Error::msg("a vector version has the facts of a raster"));
    };
    if meta.tables == 0 {
        return Err(laravel::abort_with(
            422,
            lang::get!(
                "This file was uploaded before Geotrove could answer questions about its rows. It has to be uploaded again."
            ),
        ));
    }

    Ok(meta
        .layers
        .into_iter()
        .take(meta.tables)
        .map(|layer| layer.name)
        .collect())
}

/// The layers with a table and their columns, for a page on which someone chooses what to ask. The names of the types are
/// those of the answers. Columns that cannot be asked about are left out, and so is everything of a version without tables.
pub fn tables(version: &DatasetVersion) -> laravel::Result<Vec<Value>> {
    if version.kind != Kind::Vector {
        return Ok(Vec::new());
    }
    let Meta::Vector(meta) = Meta::of(version)? else {
        return Ok(Vec::new());
    };
    let tables = meta.layers.iter().take(meta.tables).enumerate();

    Ok(tables
        .map(|(index, layer)| {
            let columns = layer.source.columns.iter().filter_map(|column| {
                let kind = type_of(&column.kind)?;

                Some(json!({ "name": column.name, "type": kind }))
            });

            json!({ "layer": index + 1, "name": layer.name, "columns": columns.collect::<Vec<_>>() })
        })
        .collect())
}

/// What `geotrove_tables` calls a type of GDAL, or `None` if nobody can ask about it, such as a list.
fn type_of(gdal: &str) -> Option<&'static str> {
    Some(match gdal {
        "Boolean" => "boolean",
        "Integer" | "Integer64" | "Int16" => "integer",
        "Real" | "Float32" => "number",
        "Date" => "date",
        "DateTime" => "time",
        "String" => "text",
        _ => return None,
    })
}

/// The number of the layer, from 0.
pub fn layer_of(version: &DatasetVersion, asked: Option<usize>) -> laravel::Result<usize> {
    let count = layers(version)?.len();
    match asked {
        None if count == 1 => Ok(0),
        Some(layer) if (1..=count).contains(&layer) => Ok(layer - 1),
        _ => Err(invalid(
            "layer",
            lang::choice!(
                count,
                "This file has :count layer. Give the number of one, from 1.",
                "This file has :count layers. Give the number of one, from 1."
            ),
        )),
    }
}

/// JSON has no number for infinity, so that is a text.
fn shown(value: Option<f64>) -> Value {
    value.map_or(Value::Null, |value| {
        Number::from_f64(value).map_or_else(|| value.to_string().into(), Value::Number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infinity_is_not_mistaken_for_no_data() {
        let values = [Some(0.1), Some(f64::NEG_INFINITY), None].map(shown);
        assert_eq!(json!(values), json!([0.1, "-inf", null]));
    }
}
