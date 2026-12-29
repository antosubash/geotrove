//! How often datasets were opened and downloaded, counted from the access log.

mod support;

use std::path::Path;

use app::models::{AccessLog, Action, AdminOpening, AgreedAccess, Dataset, User, Way};
use laravel::db::{self, col};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use support::levels::open;
use support::{administrator, dataset_of, people, user, version_of, version_with};

const ELEVATION: &str = "../tests/data/elevation-float32.tif";
const ROBOT: &str = "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)";

/// This time of day, some days ago.
fn days_ago(days: i64) -> Timestamp {
    laravel::now().minus(days.days()).into()
}

async fn line(
    dataset: &Dataset,
    person: Option<&User>,
    action: Action,
    through: Way,
    when: Timestamp,
) -> laravel::Result<AccessLog> {
    create!(AccessLog {
        user_id: person.map(|person| person.id),
        dataset_id: dataset.id,
        action: action,
        bytes_from: (action == Action::Download).then_some(0),
        through: through,
        created_at: when,
    })
    .await
}

/// The opens and downloads of a dataset, by all ways, over all days.
async fn totals(dataset: &Dataset) -> laravel::Result<(i64, i64)> {
    let rows = db::table("usage_days").filter(col("dataset_id").eq(dataset.id));
    let opens: Vec<i64> = rows.clone().pluck("opens").await?;
    let downloads: Vec<i64> = rows.pluck("downloads").await?;

    Ok((opens.iter().sum(), downloads.iter().sum()))
}

async fn rows() -> laravel::Result<u64> {
    db::table("usage_days").count().await
}

async fn count(app: &Application) {
    app.command("usage:count").await.assert_successful();
}

#[laravel::test]
async fn counting_again_or_after_missed_nights_gives_the_same_numbers(app: Application) -> laravel::Result<()> {
    let dataset = dataset_of(&user().await?).await?;
    let person = user().await?;
    line(&dataset, Some(&person), Action::Open, Way::Browser, days_ago(3)).await?;
    line(&dataset, Some(&person), Action::Open, Way::Script, days_ago(3)).await?;
    line(&dataset, Some(&person), Action::Download, Way::Browser, days_ago(1)).await?;
    // Today is not over, so it is not counted yet.
    line(
        &dataset,
        Some(&person),
        Action::Open,
        Way::Browser,
        laravel::now().into(),
    )
    .await?;

    count(&app).await;
    assert_eq!(totals(&dataset).await?, (2, 1));
    let counted = rows().await?;
    count(&app).await;
    assert_eq!((totals(&dataset).await?, rows().await?), ((2, 1), counted));

    // Two nights without a run.
    app.travel(3.days());
    count(&app).await;
    assert_eq!(totals(&dataset).await?, (3, 1));

    Ok(())
}

#[laravel::test]
async fn a_download_in_pieces_counts_once_and_robots_and_the_owner_count_nothing(
    app: Application,
) -> laravel::Result<()> {
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let version = version_with(&app, &people.dataset, "elevation.tif", Path::new(ELEVATION)).await?;
    let url = format!("/versions/{}/download", version.id);

    // Two guests and a person with an account, each in 50 pieces. Each guest starts at the first byte once.
    for piece in 0..50 {
        let range = format!("bytes={}-{}", piece * 100, piece * 100 + 99);
        app.get(url.clone()).header("range", &range).await.assert_status(206);
        app.get(url.clone())
            .header("range", &range)
            .acting_as(&people.colleague)
            .await
            .assert_status(206);
    }
    app.get(url.clone())
        .header("range", "bytes=0-99")
        .await
        .assert_status(206);
    app.get(url.clone()).header("user-agent", ROBOT).await.assert_ok();
    app.get(url.clone())
        .header("user-agent", "curl/8.5.0")
        .await
        .assert_ok();
    app.get(url.clone()).acting_as(&people.owner).await.assert_ok();

    let robots = AccessLog::query().filter(AccessLog::robot.eq(true)).count().await?;
    assert_eq!(robots, 1);
    app.travel(1.days());
    count(&app).await;
    // The first guest, the second one, `curl` and the colleague.
    assert_eq!(totals(&people.dataset).await?, (0, 4));

    Ok(())
}

#[laravel::test]
async fn a_search_engine_does_not_count_as_an_opening_and_takes_no_guests_place(
    app: Application,
) -> laravel::Result<()> {
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    version_of(&people.dataset).await?;
    let url = format!("/datasets/{}", people.dataset.id);

    app.get(url.clone()).header("user-agent", ROBOT).await.assert_ok();
    app.get(url.clone()).await.assert_ok();
    app.travel(1.days());
    count(&app).await;
    assert_eq!(totals(&people.dataset).await?, (1, 0));

    Ok(())
}

#[laravel::test]
async fn an_administrator_who_opened_the_dataset_for_an_hour_counts_nothing(app: Application) -> laravel::Result<()> {
    let dataset = dataset_of(&user().await?).await?;
    let admin = administrator().await?;
    create!(AdminOpening {
        user_id: admin.id,
        dataset_id: dataset.id,
        reason: "A complaint.",
        expires_at: Timestamp::from(laravel::now().minus(2.days()).plus(1.hours())),
        created_at: days_ago(2),
    })
    .await?;
    line(&dataset, Some(&admin), Action::Open, Way::Browser, days_ago(2)).await?;
    line(&dataset, Some(&admin), Action::Download, Way::Browser, days_ago(2)).await?;
    // After the hour, they are anyone.
    line(&dataset, Some(&admin), Action::Open, Way::Browser, days_ago(1)).await?;

    count(&app).await;
    assert_eq!(totals(&dataset).await?, (1, 0));

    Ok(())
}

async fn props(app: &Application, person: Option<&User>, url: String) -> Value {
    let request = app.get(url);
    let response = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };

    Value::Object(response.assert_inertia().page().props.clone())
}

#[laravel::test]
async fn everyone_sees_the_totals_of_a_public_dataset_and_only_the_owner_those_of_another(
    app: Application,
) -> laravel::Result<()> {
    let people = people().await?;
    version_of(&people.dataset).await?;
    let url = format!("/datasets/{}", people.dataset.id);
    line(
        &people.dataset,
        Some(&people.colleague),
        Action::Download,
        Way::Browser,
        days_ago(1),
    )
    .await?;
    count(&app).await;

    let shown = props(&app, Some(&people.owner), url.clone()).await;
    assert_eq!(shown["usage"], json!({ "opens": 0, "downloads": 1, "by_month": true }));
    let shown = props(&app, Some(&people.colleague), url.clone()).await;
    assert_eq!(shown["usage"], Value::Null);

    open(&people, Some(AgreedAccess::Public), None).await?;
    let shown = props(&app, None, url.clone()).await;
    assert_eq!(shown["usage"], json!({ "opens": 0, "downloads": 1, "by_month": false }));
    app.get(format!("{url}/usage"))
        .acting_as(&people.colleague)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_owner_sees_each_month_by_the_way_in_without_any_name(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let person = &people.colleague;
    let at = |text: &str| -> Timestamp { text.parse().expect("a time") };
    for (through, when) in [
        (Way::Browser, "2026-10-03T10:00:00Z"),
        (Way::Script, "2026-10-04T10:00:00Z"),
        (Way::Assistant, "2026-10-31T23:59:00Z"),
    ] {
        line(&people.dataset, Some(person), Action::Open, through, at(when)).await?;
    }
    line(
        &people.dataset,
        Some(person),
        Action::Download,
        Way::Script,
        at("2026-12-01T00:00:00Z"),
    )
    .await?;
    app.travel_to(at("2027-01-01T01:00:00Z"));
    count(&app).await;

    let response = app
        .get(format!("/datasets/{}/usage", people.dataset.id))
        .acting_as(&people.owner)
        .await;
    let page = response.assert_inertia().component("datasets/usage").page().clone();
    let none = json!({ "browser": 0, "script": 0, "assistant": 0 });
    assert_eq!(
        page.props["months"],
        json!([
            { "month": "2027-01", "opens": none, "downloads": none },
            { "month": "2026-12", "opens": none, "downloads": { "browser": 0, "script": 1, "assistant": 0 } },
            { "month": "2026-11", "opens": none, "downloads": none },
            { "month": "2026-10", "opens": { "browser": 1, "script": 1, "assistant": 1 }, "downloads": none },
        ])
    );
    let text = serde_json::to_string(&page.props).unwrap();
    assert!(!text.contains(&person.name) && !text.contains(&person.email));

    Ok(())
}

#[laravel::test]
async fn administrators_see_totals_of_all_datasets_and_no_dataset(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    for _ in 0..2 {
        let dataset = dataset_of(&user().await?).await?;
        line(&dataset, Some(&person), Action::Open, Way::Browser, days_ago(1)).await?;
    }
    count(&app).await;

    let response = app.get("/admin/usage").acting_as(&administrator().await?).await;
    let page = response.assert_inertia().component("admin/usage").page().clone();
    assert_eq!(page.props["months"][0]["opens"]["browser"], 2);
    let text = serde_json::to_string(&page.props).unwrap();
    assert!(!text.contains("Snow depth") && !text.contains(&person.name));
    app.get("/admin/usage").acting_as(&person).await.assert_not_found();

    Ok(())
}

/// The counting happens in the database, so the app holds no line of the log. CI counts fewer than ten million to stay
/// fast; `USAGE_LINES=10000000` counts them all.
#[laravel::test]
async fn very_many_lines_are_counted(app: Application) -> laravel::Result<()> {
    let lines: i64 = std::env::var("USAGE_LINES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(200_000);
    let dataset = dataset_of(&user().await?).await?;
    let (id, when) = (dataset.id, days_ago(1));
    db::query!(
        "insert into access_logs (dataset_id, action, through, created_at) \
         select {id}, 'open', 'browser', {when} from generate_series(1, {lines})"
    )
    .insert()
    .await?;

    count(&app).await;
    assert_eq!(totals(&dataset).await?, (lines, 0));

    Ok(())
}
