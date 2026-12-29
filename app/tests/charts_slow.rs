//! Charts whose question takes too long. The program that answers does so only for the column `fast`. All others take as
//! long as the setting `question_seconds` says.
mod support;

use std::fs;
use std::num::NonZeroU32;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use app::models::{
    AgreedAccess, ChartAnswer, Dataset, DatasetVersion, Presentation, PresentationKind, ProjectAccess, User,
};
use app::services::questions::PROGRAM;
use app::services::tokens::{self, Holder};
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
    *'"fast"'*) /bin/sleep 1; echo '{"answer":{"groups":[]}}' ;;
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

    /// What its author gets for a question about this column.
    async fn ask(&self, app: &Application, column: &str) -> u16 {
        let answer = app
            .post(format!("/versions/{}/summary", self.version.id))
            .json(json!({ "group_by": [column] }))
            .acting_as(&self.author)
            .await;

        answer.status().as_u16()
    }

    /// The same for a slow question of a program.
    async fn ask_with(&self, app: &Application, token: &str) -> u16 {
        let answer = app
            .post(format!("/api/v1/versions/{}/summary", self.version.id))
            .json(json!({ "group_by": ["a"] }))
            .token(token)
            .await;

        answer.status().as_u16()
    }

    /// And for the page with the rows, which is slow here too.
    async fn look(&self, app: &Application) -> u16 {
        let page = app
            .get(format!("/versions/{}/rows", self.version.id))
            .acting_as(&self.author)
            .await;

        page.status().as_u16()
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
    let (slow, other) = (case(&app, &["a", "b", "c"]).await?, case(&app, &["fast"]).await?);
    let (_, _, _, turn) = tokio::join!(
        slow.read(&app, "a"),
        slow.read(&app, "b"),
        // Later, so that it does not give up just before the other's turn.
        after(200, slow.read(&app, "c")),
        after(300, other.read(&app, "fast")),
    );
    assert_eq!(turn.0, 200);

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
    // Of three people, as those of one wait for each other.
    let (one, two, three) = (case(&app, &[]).await?, case(&app, &[]).await?, case(&app, &[]).await?);
    let (_, _, waited) = tokio::join!(
        one.ask(&app, "a"),
        two.ask(&app, "a"),
        after(800, three.ask(&app, "fast"))
    );
    assert_eq!(waited, 200);

    Ok(())
}

#[laravel::test]
async fn many_slow_questions_of_one_person_do_not_shut_out_others(app: Application) -> laravel::Result<()> {
    let _starts = Starts::begin().await?;
    let (slow, other) = (case(&app, &[]).await?, case(&app, &[]).await?);
    let token = tokens::issue(&slow.author, "Test", Holder::Script, false, 30).await?;
    let ways = join_all((0..6).map(async |way| {
        // The later ones would still wait when the first are over, and so be before the other's.
        sleep(Duration::from_millis(way * 100)).await;
        match way % 3 {
            0 => slow.ask(&app, "a").await,
            1 => slow.ask_with(&app, token.plain_text()).await,
            _ => slow.look(&app).await,
        }
    }));
    let (_, turn) = tokio::join!(ways, after(700, other.ask(&app, "fast")));
    assert_eq!(turn, 200);

    Ok(())
}

#[laravel::test]
async fn guests_leave_a_place_for_people_with_an_account(app: Application) -> laravel::Result<()> {
    let _starts = Starts::begin().await?;
    let (open, other) = (case(&app, &[]).await?, case(&app, &[]).await?);
    let mut dataset = Dataset::find_or_fail(open.version.dataset_id).await?;
    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    let guests = join_all((0_u8..4).map(async |network| {
        sleep(Duration::from_millis(u64::from(network) * 300)).await;
        app.post(format!("/versions/{}/summary", open.version.id))
            .json(json!({ "group_by": ["a"] }))
            .with_ip(
                format!("203.0.113.{network}")
                    .parse::<std::net::IpAddr>()
                    .expect("an address"),
            )
            .await
            .status()
            .as_u16()
    }));
    let (guests, turn) = tokio::join!(guests, after(1200, other.ask(&app, "fast")));
    // Or no guest had a question that is slow.
    assert!(guests.contains(&422), "{guests:?}");
    assert_eq!(turn, 200);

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
