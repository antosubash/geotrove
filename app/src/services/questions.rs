//! Answers questions about the values in a dataset. It does not check access: ask only after the policy has allowed it.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use geotrove_tables::{Rows, RowsAsked, Summaries, SummaryAsked, Table, TableError};
use laravel::container::{Inject, singleton};
use laravel::feature;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{InvalidInput, ValidationError};
use tokio::sync::Semaphore;
use tokio::time::{Instant, timeout_at};

use crate::models::{DatasetVersion, Kind, Meta};
use crate::services::derived_files::DerivedFiles;
use crate::services::large_files::LargeFiles;
use crate::settings;

/// Each question may take a few hundred megabytes of memory at worst, and one processor.
const AT_ONCE: usize = 2;

pub struct Questions {
    places: Arc<Semaphore>,
}

#[singleton]
async fn questions() -> laravel::Result<Questions> {
    Ok(Questions {
        places: Arc::new(Semaphore::new(AT_ONCE)),
    })
}

/// Counts a question of `asker`, and refuses it if there were too many in the last minute.
pub async fn count(asker: &str) -> laravel::Result<()> {
    let limit = feature::value(settings::questions_per_minute).await?;
    let limit = Limit::per_minute(limit.unwrap_or(settings::QUESTIONS_PER_MINUTE).get());
    rate_limit::attempt(&format!("questions:{asker}"), limit).await??;

    Ok(())
}

impl Questions {
    pub async fn rows(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        asked: RowsAsked,
    ) -> laravel::Result<Rows> {
        self.answer(files, version, asked.layer, async move |table, deadline| {
            table.answer_rows(&asked, deadline).await
        })
        .await
    }

    pub async fn summary(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        asked: SummaryAsked,
    ) -> laravel::Result<Summaries> {
        self.answer(files, version, asked.layer, async move |table, deadline| {
            table.answer_summary(&asked, deadline).await
        })
        .await
    }

    async fn answer<T, F>(
        &self,
        files: Inject<LargeFiles>,
        version: &DatasetVersion,
        layer: Option<usize>,
        ask: impl FnOnce(Table, Instant) -> F + Send + 'static,
    ) -> laravel::Result<T>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, TableError>> + Send,
    {
        let key = version.table_key(layer_of(version, layer)?);
        let seconds = feature::value(settings::question_seconds).await?;
        let time = Duration::from_secs(seconds.unwrap_or(settings::QUESTION_SECONDS).get().into());
        let deadline = Instant::now() + time;
        let place = timeout_at(deadline, Arc::clone(&self.places).acquire_owned())
            .await
            .map_err(|_| laravel::abort_with(429, "Geotrove is busy with other questions. Try again in a minute."))??;

        // Goes on if whoever asked gives up, so that its place is free only when the work has really ended.
        let id = version.id;
        let answering = tokio::spawn(async move {
            let _place = place;
            let size = files.size(&key).await?;
            let size = size.ok_or_else(|| laravel::Error::msg(format!("the file {key} is missing in storage")))?;
            let table = Table::open(Arc::new(DerivedFiles::new(files, time)), key.into(), size, deadline).await;
            let answer = match table {
                Ok(table) => ask(table, deadline).await,
                Err(error) => Err(error),
            };

            answer.map_err(|error| match error {
                TableError::Refused { field, message } => invalid(&field, message),
                TableError::TooSlow => laravel::abort_with(
                    422,
                    format!(
                        "The answer takes longer than {} seconds. Ask about fewer columns, or download the file.",
                        time.as_secs()
                    ),
                ),
                TableError::TooLarge => laravel::abort_with(
                    422,
                    "Some values are too large to ask about. Ask about other columns, or download the file.",
                ),
                error => laravel::Error::msg(format!("the table of version {id}: {error}")),
            })
        });

        answering.await?
    }
}

fn invalid(field: &str, message: String) -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add(field, message);

    ValidationError::Invalid(errors).into()
}

/// The number of the layer, from 0.
fn layer_of(version: &DatasetVersion, asked: Option<usize>) -> laravel::Result<usize> {
    if version.kind != Kind::Vector {
        return Err(laravel::abort_with(422, "Only vector data has rows to ask about."));
    }
    let Meta::Vector(meta) = Meta::of(version)? else {
        return Err(laravel::Error::msg("a vector version has the facts of a raster"));
    };
    if meta.tables == 0 {
        return Err(laravel::abort_with(
            422,
            "This file was uploaded before Geotrove could answer questions about its rows. It has to be uploaded again.",
        ));
    }
    match asked {
        None if meta.tables == 1 => Ok(0),
        Some(layer) if (1..=meta.tables).contains(&layer) => Ok(layer - 1),
        _ => Err(invalid(
            "layer",
            format!("This file has {} layers. Give the number of one, from 1.", meta.tables),
        )),
    }
}
