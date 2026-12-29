//! The answers behind published charts. A version never changes, so each question is asked once and its answer kept: a
//! page with many readers would otherwise take the places of everyone else's questions. It does not check access: ask only
//! after `presentations::shown_to` has left the chart in.

use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;
use std::time::Duration;

use geotrove_tables::{Question, SUMMARY_VERSION, SummaryAsked};
use laravel::container::{Inject, singleton};
use laravel::model::update;
use laravel::prelude::*;
use laravel::{cache, db, lang, task};
use serde_json::Value;
use tokio::sync::{Mutex, Semaphore};
use tokio::time::timeout;

use crate::models::{ChartAnswer, DatasetVersion};
use crate::services::large_files::LargeFiles;
use crate::services::questions::{self, Questions};

/// Fewer than there are places for questions, so that charts never take all.
const AT_ONCE: usize = 1;

/// The most answers of one version, so that nobody fills the disk with them. Those read longest ago go first, and are
/// asked for again if someone still reads them.
const MOST_KEPT: i64 = 1000;

pub struct Charts {
    places: Arc<Semaphore>,
    /// Only one chart of each author waits for a place, or someone with many slow ones would shut out all others. A
    /// fixed number, as in `turns.rs`: two authors that share one only wait for each other.
    authors: [Arc<Mutex<()>>; 64],
    hasher: RandomState,
}

#[singleton]
async fn charts() -> laravel::Result<Charts> {
    Ok(Charts {
        places: Arc::new(Semaphore::new(AT_ONCE)),
        authors: std::array::from_fn(|_| Arc::default()),
        hasher: RandomState::new(),
    })
}

/// A question about a version, as its answer is kept.
#[derive(Clone)]
pub struct Asked {
    version: DatasetVersion,
    question: SummaryAsked,
    hash: String,
}

impl Asked {
    pub fn new(version: DatasetVersion, question: SummaryAsked) -> laravel::Result<Self> {
        let hash = super::hex_sha256(&serde_json::to_string(&(SUMMARY_VERSION, &question))?);

        Ok(Self {
            version,
            question,
            hash,
        })
    }

    /// Where it is noted that the file gave no answer.
    fn failure(&self) -> String {
        format!("chart-failed:{}:{}", self.version.id, self.hash)
    }

    /// What is known without asking the file: the answer, or that there was none a while ago.
    pub async fn known(&self) -> laravel::Result<Option<laravel::Result<Value>>> {
        let kept = ChartAnswer::query()
            .filter(ChartAnswer::version_id.eq(self.version.id) & ChartAnswer::question_hash.eq(&self.hash))
            .first()
            .await?;
        let Some(mut kept) = kept else {
            return Ok(cache::has(&self.failure()).await?.then(|| Err(cannot_be_shown())));
        };
        let answer = serde_json::from_str(&kept.answer)?;
        // Once a day is enough to know that it is read.
        if kept.used_at < laravel::now().minus(1.day()).into() {
            update!(kept {
                used_at: laravel::now()
            })
            .await?;
        }

        Ok(Some(Ok(answer)))
    }

    /// Asks the file, and keeps what it says. That counts for the author of the chart, whoever reads it.
    async fn ask(self, files: Inject<LargeFiles>, author_id: u64) -> laravel::Result<Value> {
        // Laravel's own answer would name the limit, and so tell a reader about charts that they do not see.
        questions::count(&format!("charts:{author_id}"))
            .await
            .map_err(|error| {
                if error.status() == 429 {
                    questions::busy()
                } else {
                    error
                }
            })?;
        let questions = laravel::resolve::<Questions>().await?;
        let question = Question::Summary(self.question.clone());
        match questions.answer(files, &self.version, question).await {
            Ok(answer) => {
                self.keep(&answer).await?;
                Ok(answer)
            }
            // Others had all places. This says nothing about the question.
            Err(error) if error.status() == 429 => Err(error),
            Err(error) => {
                // Or each reader would take the place for as long again. What the file cannot answer now, it can hardly
                // answer later, but the storage may be back soon.
                let pause = if error.status() == 422 { 1.hour() } else { 1.minute() };
                cache::put(&self.failure(), true, pause).await?;
                if error.status() != 422 {
                    laravel::report(error);
                }
                Err(cannot_be_shown())
            }
        }
    }

    /// Keeps nothing if another process has done so, or if the version is gone meanwhile.
    async fn keep(&self, answer: &Value) -> laravel::Result<()> {
        let (version, hash, answer, now) = (self.version.id, &self.hash, answer.to_string(), laravel::now());
        db::query!(
            "INSERT INTO chart_answers (version_id, question_hash, answer, used_at)
            SELECT id, {hash}, {answer}, {now} FROM dataset_versions WHERE id = {version}
            ON CONFLICT DO NOTHING"
        )
        .statement()
        .await?;
        db::query!(
            "DELETE FROM chart_answers WHERE id IN (
                SELECT id FROM chart_answers WHERE version_id = {version} ORDER BY used_at DESC, id DESC OFFSET {MOST_KEPT}
            )"
        )
        .delete()
        .await?;

        Ok(())
    }
}

impl Charts {
    /// The answer, from the file if it is not known. A reader can wait long for it, so check access again afterwards.
    pub async fn answer(&self, files: Inject<LargeFiles>, author_id: u64, asked: Asked) -> laravel::Result<Value> {
        // Longer than the chart before may take, so that a slow one does not cost the next its turn, and with the
        // default shorter than a proxy waits.
        let patience = Duration::from_secs(2 * questions::seconds().await?);

        timeout(patience, self.wait_for(files, author_id, asked))
            .await
            .map_err(|_| questions::busy())?
    }

    async fn wait_for(&self, files: Inject<LargeFiles>, author_id: u64, asked: Asked) -> laravel::Result<Value> {
        let author = &self.authors[self.hasher.hash_one(author_id) as usize % self.authors.len()];
        let author = Arc::clone(author).lock_owned().await;
        // Whoever was here before may have asked the same. All readers of a chart would otherwise wait for a place, one
        // after the other.
        if let Some(known) = asked.known().await? {
            return known;
        }
        let place = Arc::clone(&self.places).acquire_owned().await?;
        // So may another author.
        if let Some(known) = asked.known().await? {
            return known;
        }

        // Goes on if the reader gives up, or a slow question would be asked again and again. The turn goes with it.
        let asking = task::spawn(async move {
            let _turn = (author, place);
            asked.ask(files, author_id).await
        });

        asking.await?
    }
}

/// The reason is for the author, who sees it when trying the chart.
fn cannot_be_shown() -> laravel::Error {
    laravel::abort_with(422, lang::get!("This chart cannot be shown at the moment."))
}
