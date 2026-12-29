//! Charts whose question takes too long. The program that answers does so only for the column `fast`. All others take as
//! long as the setting `question_seconds` says.
mod support;

use std::fs;
use std::num::NonZeroU32;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use app::models::{ChartAnswer, DatasetVersion, Presentation, PresentationKind, ProjectAccess, User};
use app::services::questions::PROGRAM;
use app::settings;
use futures_util::future::join_all;
use laravel::feature;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::presentations::{draft_by, publish_in};
use support::{dataset_of, project_of, user, vector};
use tempfile::TempDir;
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::{sleep, timeout};

/// The folder with the program, which notes each start in the file `started`.
static FOLDER: LazyLock<TempDir> = LazyLock::new(|| {
    let folder = tempfile::tempdir().expect("a folder");
    let program = folder.path().join("never");
    let text = r#"#!/bin/sh
echo one >> "${0%/*}/started"
read -r task
case "$task" in
    *'"fast"'*) /bin/sleep 0.5; echo '{"answer":{"groups":[]}}' ;;
    *) exec /bin/sleep 60 ;;
esac
"#;
    fs::write(&program, text).expect("a program");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).expect("a program that can run");
    PROGRAM.set(program).expect("no other program in this file");

    folder
});

/// `cargo test` runs these in one process, and each counts the starts.
static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

struct Starts(#[expect(dead_code, reason = "it only has to live")] MutexGuard<'static, ()>);

impl Starts {
    async fn begin() -> laravel::Result<Self> {
        let turn = ONE_AT_A_TIME.lock().await;
        let _ = fs::remove_file(Self::file());
        feature::activate_with(settings::question_seconds, NonZeroU32::new(2).expect("some")).await?;

        Ok(Self(turn))
    }

    fn file() -> std::path::PathBuf {
        Path::join(FOLDER.path(), "started")
    }

    fn count(&self) -> usize {
        fs::read_to_string(Self::file()).map_or(0, |text| text.lines().count())
    }
}

struct Case {
    author: User,
    version: DatasetVersion,
    made: Presentation,
}

/// A dashboard with these charts, each asking something else.
async fn case(app: &Application, charts: &[&str]) -> laravel::Result<Case> {
    let author = user().await?;
    let (_dir, file) = vector::cities();
    let version = vector::vector_version(app, &dataset_of(&author).await?, &file).await?;
    let tiles: Vec<Value> = charts
        .iter()
        .map(|id| {
            json!({ "id": format!("tile-{id}"), "type": "bars", "chart": {
                "id": id, "version_id": version.id, "question": { "group_by": [id] },
            } })
        })
        .collect();
    let content = json!({ "title": "Cities", "tiles": tiles });
    let mut made = draft_by(&author, PresentationKind::Dashboard, &content).await?;
    publish_in(&mut made, &project_of(&author, ProjectAccess::Public).await?).await?;

    Ok(Case { author, version, made })
}

impl Case {
    /// The status, and for a refusal its text.
    async fn read(&self, app: &Application, part: &str) -> (u16, String) {
        let answer = app
            .get(format!("/presentations/{}/charts/{part}", self.made.id))
            .header("accept", "application/json")
            .acting_as(&self.author)
            .await;

        (answer.status().as_u16(), answer.text())
    }
}

async fn after<T>(milliseconds: u64, work: impl Future<Output = T>) -> T {
    sleep(Duration::from_millis(milliseconds)).await;
    work.await
}

#[laravel::test]
async fn charts_leave_a_place_for_other_questions(app: Application) -> laravel::Result<()> {
    let starts = Starts::begin().await?;
    let (one, two) = (case(&app, &["a"]).await?, case(&app, &["a"]).await?);
    let running = after(1500, async { starts.count() });
    let (slow, _, running) = tokio::join!(one.read(&app, "a"), two.read(&app, "a"), running);
    assert_eq!((slow.0, running), (422, 1));
    // The reason is for the author, who sees it when trying the chart.
    assert!(
        slow.1.contains("This chart cannot be shown at the moment."),
        "{}",
        slow.1
    );
    assert_eq!(ChartAnswer::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_chart_that_failed_is_left_alone_for_a_while(app: Application) -> laravel::Result<()> {
    let starts = Starts::begin().await?;
    let it = case(&app, &["a"]).await?;
    for (minutes, expected) in [(0, 1), (0, 1), (30, 1), (31, 2)] {
        app.travel(minutes.minutes());
        assert_eq!(it.read(&app, "a").await.0, 422);
        assert_eq!(starts.count(), expected);
    }

    Ok(())
}

#[laravel::test]
async fn many_slow_charts_of_one_author_do_not_shut_out_others(app: Application) -> laravel::Result<()> {
    let _starts = Starts::begin().await?;
    let (slow, other) = (case(&app, &["a", "b", "c"]).await?, case(&app, &["a"]).await?);
    let (_, _, _, turn) = tokio::join!(
        slow.read(&app, "a"),
        slow.read(&app, "b"),
        // Later, so that it does not give up just before the other's turn.
        after(200, slow.read(&app, "c")),
        after(300, other.read(&app, "a")),
    );
    // 429 would say that it was never asked.
    assert_eq!(turn.0, 422);

    Ok(())
}

/// Only the first of them needs a place.
#[laravel::test]
async fn readers_of_one_chart_do_not_wait_behind_slow_ones(app: Application) -> laravel::Result<()> {
    let _starts = Starts::begin().await?;
    let (slow, popular) = (case(&app, &["a", "b", "c", "d"]).await?, case(&app, &["fast"]).await?);
    let slow_ones = join_all(["a", "b", "c", "d"].map(|part| slow.read(&app, part)));
    let readers = join_all((0..8).map(|_| popular.read(&app, "fast")));
    let (_, answers) = tokio::join!(slow_ones, after(100, readers));
    let statuses: Vec<_> = answers.iter().map(|answer| answer.0).collect();
    assert_eq!(statuses, [200; 8]);

    Ok(())
}

/// A question that waited for others has its whole time once it is asked.
#[laravel::test]
async fn waiting_does_not_count_as_answering(app: Application) -> laravel::Result<()> {
    let _starts = Starts::begin().await?;
    let it = case(&app, &["a"]).await?;
    let ask = async |column: &str| {
        let answer = app
            .post(format!("/versions/{}/summary", it.version.id))
            .json(json!({ "group_by": [column] }))
            .acting_as(&it.author)
            .await;
        answer.status().as_u16()
    };
    let (_, _, waited) = tokio::join!(ask("a"), ask("b"), after(300, ask("fast")));
    assert_eq!(waited, 200);

    Ok(())
}

#[laravel::test]
async fn a_reader_who_leaves_does_not_stop_the_question(app: Application) -> laravel::Result<()> {
    let starts = Starts::begin().await?;
    let it = case(&app, &["a"]).await?;
    for _ in 0..2 {
        let gone = timeout(Duration::from_millis(700), it.read(&app, "a")).await;
        assert!(gone.is_err());
    }
    assert_eq!(it.read(&app, "a").await.0, 422);
    assert_eq!(starts.count(), 1);

    Ok(())
}

#[laravel::test]
async fn access_that_ends_during_the_question_counts(app: Application) -> laravel::Result<()> {
    let _starts = Starts::begin().await?;
    let it = case(&app, &["a"]).await?;
    let mut version = it.version.clone();
    let withdraw = after(700, async {
        update!(version {
            withdrawn_at: Some(laravel::now())
        })
        .await
    });
    let (answer, withdrawn) = tokio::join!(it.read(&app, "a"), withdraw);
    withdrawn?;
    assert_eq!(answer.0, 404);

    Ok(())
}
