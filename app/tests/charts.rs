//! The charts of published stories and dashboards: who gets their numbers, and how seldom a file is asked for them.
//! `crates/tables/tests` compares the numbers with GDAL's.
mod support;

use std::fs::File;
use std::num::NonZeroU32;
use std::sync::Arc;

use app::models::{
    AccessLog, ChartAnswer, Dataset, DatasetVersion, Presentation, PresentationKind, Project, ProjectAccess, User,
};
use app::services::large_files::LargeFiles;
use app::services::publishing;
use app::settings;
use arrow_array::{ArrayRef, RecordBatch, StringArray};
use futures_util::future::join_all;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::{db, feature};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::properties::WriterProperties;
use serde_json::Value;
use support::presentations::{draft_by, publish_in, save};
use support::table::table_version;
use support::{dataset_of, grant, project_of, user, vector};

/// A dashboard about the cities, published for everyone, whose dataset is private.
struct Case {
    author: User,
    version: DatasetVersion,
    made: Presentation,
    project: Project,
}

fn by_country() -> Value {
    json!({ "group_by": ["country"], "summaries": [{ "of": "sum", "column": "people" }] })
}

fn dashboard(version: &DatasetVersion, question: &Value) -> Value {
    json!({ "title": "Cities", "tiles": [
        { "id": "tile", "type": "bars", "chart": { "id": "chart", "version_id": version.id, "question": question } },
    ] })
}

async fn case(app: &Application) -> laravel::Result<Case> {
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let (_dir, file) = vector::cities();
    let version = vector::vector_version(app, &dataset, &file).await?;
    let project = project_of(&author, ProjectAccess::Public).await?;
    let content = dashboard(&version, &by_country());
    let mut made = draft_by(&author, PresentationKind::Dashboard, &content).await?;
    publish_in(&mut made, &project).await?;

    Ok(Case {
        author,
        version,
        made,
        project,
    })
}

impl Case {
    fn address(&self) -> String {
        self.address_of("chart")
    }

    fn address_of(&self, part: &str) -> String {
        format!("/presentations/{}/charts/{part}", self.made.id)
    }

    async fn reader(&self) -> laravel::Result<User> {
        let reader = user().await?;
        let dataset = Dataset::find_or_fail(self.version.dataset_id).await?;
        grant(&dataset, &reader, None).await?;

        Ok(reader)
    }
}

/// So many questions may be asked for the charts of one author in a minute.
async fn allow(questions: u32) -> laravel::Result<()> {
    feature::activate_with(
        settings::questions_per_minute,
        NonZeroU32::new(questions).expect("some"),
    )
    .await
}

#[laravel::test]
async fn a_chart_has_the_numbers_of_the_question(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let tried = app
        .post(format!("/versions/{}/summary", it.version.id))
        .json(by_country())
        .acting_as(&it.author)
        .await
        .assert_ok()
        .json();
    // As `count(distinct adm0name)` in GDAL's SQL says.
    assert_eq!(tried["group_count"], 46);

    let reader = it.reader().await?;
    for _ in 0..2 {
        let chart = app.get(it.address()).acting_as(&reader).await.assert_ok().json();
        assert_eq!(chart, tried);
    }

    Ok(())
}

#[laravel::test]
async fn a_table_has_charts_and_a_choice_but_no_layer(app: Application) -> laravel::Result<()> {
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let version = table_version(&app, &dataset).await?;
    let project = project_of(&author, ProjectAccess::Public).await?;
    let question = json!({ "group_by": ["code"], "summaries": [{ "of": "sum", "column": "people" }] });
    let mut content = dashboard(&version, &question);
    content["choice"] = json!({
        "id": "choice", "title": "Code", "values": ["007"], "version_id": version.id,
        "columns": [{ "version_id": version.id, "layer": 1, "column": "code" }],
    });

    let empty = draft_by(&author, PresentationKind::Dashboard, &json!({ "title": "Cities" })).await?;
    save(&app, &empty, &author, empty.revision, &content).await.assert_ok();
    let mut made = Presentation::find_or_fail(empty.id).await?;
    publish_in(&mut made, &project).await?;
    // Saving gave the parts ids of the server.
    let part = made.draft["tiles"][0]["chart"]["id"]
        .as_str()
        .expect("an id")
        .to_owned();
    let chart = app
        .get(format!("/presentations/{}/charts/{part}?choice=007", made.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .json();
    assert_eq!(chart["groups"][0]["summaries"][0], 5);

    // A map draws places, which a table does not have.
    content["layers"] = json!([{ "id": "layer", "version_id": version.id }]);
    content["tiles"] = json!([content["tiles"][0].clone(), { "id": "map", "type": "map" }]);
    let stored = Presentation::find_or_fail(made.id).await?;
    let refused = save(&app, &stored, &author, stored.revision, &content);
    let refusal = refused.await.assert_unprocessable().json();
    assert_eq!(
        refusal["errors"]["content.layers.0.version_id"][0],
        "This file has no places, so it cannot be used here."
    );

    Ok(())
}

#[laravel::test]
async fn a_line_can_run_across_columns(app: Application) -> laravel::Result<()> {
    let author = user().await?;
    let dataset = dataset_of(&author).await?;
    let version = table_version(&app, &dataset).await?;
    let project = project_of(&author, ProjectAccess::Public).await?;
    let question = json!({ "across": { "of": "sum", "columns": ["people"] } });
    let tile = |kind: &str, question: &Value| {
        let mut content = dashboard(&version, question);
        content["tiles"][0]["type"] = json!(kind);
        content
    };
    let empty = draft_by(&author, PresentationKind::Dashboard, &json!({ "title": "Years" })).await?;

    // Only a line has its points from columns, and it says nothing else about groups.
    let with_groups = json!({ "group_by": ["code"], "across": { "of": "sum", "columns": ["people"] } });
    for content in [tile("bars", &question), tile("line", &with_groups)] {
        let refused = save(&app, &empty, &author, empty.revision, &content).await;
        let refusal = refused.assert_unprocessable().json();
        assert!(
            !refusal["errors"]["content.tiles.0.chart.question"].is_null(),
            "{refusal}"
        );
    }

    save(&app, &empty, &author, empty.revision, &tile("line", &question))
        .await
        .assert_ok();
    let mut made = Presentation::find_or_fail(empty.id).await?;
    publish_in(&mut made, &project).await?;
    let part = made.draft["tiles"][0]["chart"]["id"]
        .as_str()
        .expect("an id")
        .to_owned();
    let chart = app
        .get(format!("/presentations/{}/charts/{part}", made.id))
        .acting_as(&author)
        .await
        .assert_ok()
        .json();
    assert_eq!(chart["groups"][0]["values"], json!(["people"]));
    assert_eq!(chart["groups"][0]["summaries"], json!([23]));

    Ok(())
}

#[laravel::test]
async fn a_hundred_readers_at_once_cause_one_question(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = it.reader().await?;
    let another = it.reader().await?;
    // It counts for the author, whoever reads.
    allow(1).await?;
    let readers = (0..100).map(|number| {
        let reader = if number % 2 == 0 { &reader } else { &another };
        app.get(it.address()).acting_as(reader).into_future()
    });
    for answer in join_all(readers).await {
        answer.assert_ok();
    }
    assert_eq!(ChartAnswer::query().count().await?, 1);

    // Another question would be the second in this minute.
    let mut made = Presentation::find_or_fail(it.made.id).await?;
    let content = dashboard(&it.version, &json!({ "group_by": ["name"] }));
    update!(made { published: content }).await?;
    let refused = app
        .get(it.address())
        .header("accept", "application/json")
        .acting_as(&another)
        .await;
    assert_eq!(refused.status(), 429);
    // Laravel's own answer would say how many charts this author has, also those that the reader does not see.
    let text = refused.text();
    assert!(text.contains("busy with other questions"), "{text}");
    assert!(
        refused
            .headers()
            .keys()
            .all(|name| !name.as_str().contains("ratelimit"))
    );

    Ok(())
}

/// PostgreSQL has no JSON with this character, and a GeoParquet file can hold it.
#[laravel::test]
async fn any_text_in_the_file_can_be_kept(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("table.parquet");
    let texts: ArrayRef = Arc::new(StringArray::from(vec!["a\0b"]));
    let rows = RecordBatch::try_from_iter([("country", texts)]).expect("one column");
    let settings = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::default()))
        .build();
    let mut writer = ArrowWriter::try_new(File::create(&path)?, rows.schema(), Some(settings)).expect("a table");
    writer.write(&rows).expect("a row");
    writer.close().expect("a file");
    let files = app.resolve::<LargeFiles>().await;
    files.store_file(&it.version.table_key(0), &path).await?;
    let mut made = Presentation::find_or_fail(it.made.id).await?;
    let content = dashboard(&it.version, &json!({ "group_by": ["country"] }));
    update!(made { published: content }).await?;

    for _ in 0..2 {
        let answer = app.get(it.address()).acting_as(&it.author).await.assert_ok().json();
        assert_eq!(answer["groups"][0]["values"], json!(["a\0b"]));
    }

    Ok(())
}

/// Or someone could fill the disk with the answers to ever new questions.
#[laravel::test]
async fn a_version_keeps_a_limited_number_of_answers(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let id = it.version.id;
    db::query!(
        "INSERT INTO chart_answers (version_id, question_hash, answer, used_at)
        SELECT {id}, number::text, '1', '2020-01-01'::timestamp + number * interval '1 day'
        FROM generate_series(1, 1005) AS number"
    )
    .statement()
    .await?;
    app.get(it.address()).acting_as(&it.author).await.assert_ok();
    let left = ChartAnswer::query().order_by(ChartAnswer::used_at.asc()).get().await?;
    assert_eq!((left.len(), left[0].question_hash.as_str()), (1000, "7"));

    Ok(())
}

#[laravel::test]
async fn a_kept_answer_opens_nothing(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = it.reader().await?;
    app.get(it.address()).acting_as(&reader).await.assert_ok();

    let stranger = user().await?;
    for refused in [
        app.get(it.address()).await,
        app.get(it.address_of("other")).await,
        app.get(it.address()).acting_as(&stranger).await,
        // The id of the tile is not that of its chart.
        app.get(it.address_of("tile")).acting_as(&reader).await,
    ] {
        assert_eq!(refused.status(), 404);
    }

    let mut version = DatasetVersion::find_or_fail(it.version.id).await?;
    update!(version {
        withdrawn_at: Some(laravel::now())
    })
    .await?;
    assert_eq!(app.get(it.address()).acting_as(&reader).await.status(), 404);
    assert_eq!(app.get(it.address()).acting_as(&it.author).await.status(), 404);

    Ok(())
}

#[laravel::test]
async fn a_chart_ends_with_its_publishing(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = it.reader().await?;
    let get = async || app.get(it.address()).acting_as(&reader).await.status().as_u16();
    assert_eq!(get().await, 200);

    save(&app, &it.made, &it.author, 0, &json!({ "title": "Cities" }))
        .await
        .assert_ok();
    assert_eq!(get().await, 200, "a draft changes nothing for readers");
    let author = app::policies::Visitor::in_browser(Some(it.author.clone()));
    publishing::publish(&author, it.made.id, it.project.id, 1).await?;
    assert_eq!(get().await, 404);

    publishing::take_down(&author, it.made.id).await?;
    assert_eq!(app.get(it.address()).acting_as(&it.author).await.status(), 404);

    Ok(())
}

#[laravel::test]
async fn answers_that_nobody_reads_go_after_the_days_in_the_setting(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let read = async || {
        app.get(it.address()).acting_as(&it.author).await.assert_ok();
    };
    let clean = async || {
        app.command("leftovers:clean").await.assert_successful();
        ChartAnswer::query().count().await
    };
    read().await;
    app.travel(20.days());
    read().await;
    app.travel(20.days());
    assert_eq!(clean().await?, 1, "read 20 days ago");
    app.travel(11.days());
    assert_eq!(clean().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_owner_sees_who_read_a_chart(app: Application) -> laravel::Result<()> {
    let it = case(&app).await?;
    let reader = it.reader().await?;
    for _ in 0..2 {
        app.get(it.address()).acting_as(&reader).await.assert_ok();
    }
    let lines = AccessLog::query().get().await?;
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (lines[0].user_id, lines[0].version_id),
        (Some(reader.id), Some(it.version.id))
    );

    Ok(())
}
