//! Who opened and downloaded a dataset, as its owner sees it.

mod support;

use app::models::{AccessLog, Action, AgreedAccess, Dataset, DatasetVersion, User, Way};
use app::services::tokens::{self, Holder};
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use support::levels::open;
use support::mcp::{call, send};
use support::raster::{LATITUDE, LONGITUDE, ZOOM, elevation, raster_version};
use support::{dataset_of, grant, people, tile_at, user, version_of, version_with};

const ELEVATION: &str = "../tests/data/elevation-float32.tif";

fn at(text: &str) -> Timestamp {
    text.parse().expect("a time")
}

async fn entry(
    dataset: &Dataset,
    person: Option<&User>,
    action: Action,
    bytes_from: Option<i64>,
    when: &str,
) -> laravel::Result<AccessLog> {
    create!(AccessLog {
        user_id: person.map(|person| person.id),
        dataset_id: dataset.id,
        action: action,
        bytes_from: bytes_from,
        through: Way::Browser,
        created_at: at(when),
    })
    .await
}

async fn entries(app: &Application, owner: &User, dataset: &Dataset, page: &str) -> Value {
    let page = app
        .get(format!("/datasets/{}/log{page}", dataset.id))
        .acting_as(owner)
        .await
        .assert_inertia()
        .component("datasets/log")
        .page()
        .clone();

    page.props["entries"].clone()
}

async fn count() -> laravel::Result<u64> {
    AccessLog::query().count().await
}

#[laravel::test]
async fn opening_the_page_is_written_once_an_hour_for_each_person(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    let version = version_of(dataset).await?;
    let url = format!("/datasets/{}", dataset.id);
    let second = user().await?;
    grant(dataset, &second, None).await?;

    app.get(url.clone()).acting_as(&people.colleague).await.assert_ok();
    app.get(url.clone()).acting_as(&people.colleague).await.assert_ok();
    let rows = AccessLog::query().get().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(
        (row.user_id, row.dataset_id, row.version_id, row.action, row.bytes_from),
        (
            Some(people.colleague.id),
            dataset.id,
            Some(version.id),
            Action::Open,
            None
        )
    );

    app.get(url.clone()).acting_as(&second).await.assert_ok();
    assert_eq!(count().await?, 2);

    app.travel(59.minutes());
    app.get(url.clone()).acting_as(&people.colleague).await.assert_ok();
    assert_eq!(count().await?, 2);

    app.travel(2.minutes());
    app.get(url.clone()).acting_as(&people.colleague).await.assert_ok();
    assert_eq!(count().await?, 3);

    Ok(())
}

#[laravel::test]
async fn visits_of_guests_are_written_once_an_hour_for_each_network(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let url = format!("/datasets/{}", people.dataset.id);

    app.get(url.clone()).await.assert_ok();
    app.get(url.clone()).await.assert_ok();
    // Nobody has shown that this address is theirs, so the owner is given no name.
    app.get(url.clone())
        .acting_as(people.named("unverified account"))
        .await
        .assert_ok();
    let rows = AccessLog::query().get().await?;
    let seen: Vec<_> = rows.iter().map(|row| (row.user_id, row.action)).collect();
    assert_eq!(seen, [(None, Action::Open)]);

    app.travel(61.minutes());
    app.get(url).await.assert_ok();
    assert_eq!(count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn visits_that_show_nothing_and_the_owners_own_are_not_written(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let url = format!("/datasets/{}", people.dataset.id);

    app.get(url.clone()).acting_as(&people.owner).await.assert_ok();
    app.request(laravel::axum::http::Method::HEAD, url.clone())
        .acting_as(&people.colleague)
        .await
        .assert_ok();
    for (_, person) in &people.refused {
        let request = app.get(url.clone());
        match person {
            Some(person) => request.acting_as(person).await,
            None => request.await,
        }
        .assert_not_found();
    }
    assert_eq!(count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn reads_with_a_token_are_written_with_the_way_in(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut dataset = people.dataset.clone();
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    let version = raster_version(&app, &dataset, &elevation().1).await?;
    let url = format!("/api/datasets/{}", dataset.id);
    let one = json!({ "dataset_id": dataset.id });
    let ben = &people.colleague;
    let script = tokens::issue(ben, "Script", Holder::Script, false, 30).await?;
    let assistant = tokens::issue(ben, "Assistant", Holder::Assistant, false, 30).await?;

    // The page, the script and the assistant each have a line of their own, once an hour.
    for _ in 0..2 {
        app.get(format!("/datasets/{}", dataset.id))
            .acting_as(ben)
            .await
            .assert_ok();
        app.get(&url).token(script.plain_text()).await.assert_ok();
        for tool in ["get_dataset", "preview_dataset"] {
            let result = call(&app, assistant.plain_text(), tool, one.clone()).await;
            assert_ne!(result["isError"], true, "{result}");
        }
    }
    let written = async || -> laravel::Result<Vec<_>> {
        let rows = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
        Ok(rows
            .iter()
            .map(|row| (row.user_id, row.version_id, row.action, row.through, row.token_id))
            .collect())
    };
    let line = |way, token| (Some(ben.id), Some(version.id), Action::Open, way, token);
    let expected = [
        line(Way::Browser, None),
        line(Way::Script, Some(script.token().id)),
        line(Way::Assistant, Some(assistant.token().id)),
    ];
    assert_eq!(written().await?, expected);

    // What shows nothing is not written: `HEAD`, a list, a refusal, and the owner's own reads.
    app.request(laravel::axum::http::Method::HEAD, &url)
        .token(script.plain_text())
        .await
        .assert_ok();
    let stranger = tokens::issue(&user().await?, "Stranger", Holder::Assistant, false, 30).await?;
    app.get(&url).token(stranger.plain_text()).await.assert_not_found();
    call(&app, stranger.plain_text(), "get_dataset", one.clone()).await;
    call(&app, assistant.plain_text(), "find_datasets", json!({})).await;
    let own = tokens::issue(&people.owner, "Own", Holder::Assistant, false, 30).await?;
    app.get(&url).token(own.plain_text()).await.assert_ok();
    call(&app, own.plain_text(), "get_dataset", one.clone()).await;
    assert_eq!(written().await?, expected);

    // Each tool writes it, whichever comes first.
    for (tool, lines) in [("preview_dataset", 4), ("get_dataset", 5)] {
        app.travel(61.minutes());
        call(&app, assistant.plain_text(), tool, one.clone()).await;
        assert_eq!(count().await?, lines, "{tool}");
    }

    Ok(())
}

/// Nobody has shown that the address of the account is theirs, so it counts as a guest.
#[laravel::test]
async fn a_guest_with_a_token_is_written_without_a_name(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let guest = people.named("unverified account");
    let first = tokens::issue(guest, "First", Holder::Script, false, 30).await?;
    let second = tokens::issue(guest, "Second", Holder::Script, false, 30).await?;

    for token in [&first, &first, &second] {
        app.get(format!("/api/datasets/{}", people.dataset.id))
            .token(token.plain_text())
            .await
            .assert_ok();
    }
    let rows = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
    let seen: Vec<_> = rows
        .iter()
        .map(|row| (row.user_id, row.through, row.token_id))
        .collect();
    let line = |token| (None, Way::Script, Some(token));
    assert_eq!(seen, [line(first.token().id), line(second.token().id)]);

    Ok(())
}

#[laravel::test]
async fn visits_at_the_same_time_are_written_once(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let url = format!("/datasets/{}", people.dataset.id);
    let ask = || async { app.get(url.clone()).acting_as(&people.colleague).await };

    let (a, b, c, d) = tokio::join!(ask(), ask(), ask(), ask());
    for response in [a, b, c, d] {
        response.assert_ok();
    }
    assert_eq!(count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn the_owner_sees_who_did_what_and_when_newest_first(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    let version = version_with(&app, dataset, "a.tif", std::path::Path::new(ELEVATION)).await?;
    let url = format!("/datasets/{}", dataset.id);
    app.get(url).acting_as(&people.colleague).await.assert_ok();
    app.travel(1.minutes());
    app.get(format!("/versions/{}/download", version.id))
        .acting_as(&people.colleague)
        .await
        .assert_ok();

    // Another dataset of the same owner has a log of its own.
    let other = dataset_of(&people.owner).await?;
    entry(
        &other,
        Some(&people.colleague),
        Action::Open,
        None,
        "2026-01-01T10:00:00Z",
    )
    .await?;

    let seen = entries(&app, &people.owner, dataset, "").await;
    let data = seen["data"].as_array().expect("a list");
    assert_eq!(data.len(), 2, "{seen}");
    for (row, action) in data.iter().zip(["download", "open"]) {
        assert_eq!(row["action"], action);
        assert_eq!(row["name"], people.colleague.name.as_str());
        assert_eq!(row["guest"], false);
        assert_eq!(row["version"], 1);
        assert!(row["at"].as_str().is_some_and(|at| at.parse::<Timestamp>().is_ok()));
    }
    assert!(!seen.to_string().contains(&people.colleague.email), "{seen}");

    Ok(())
}

#[laravel::test]
async fn there_are_fifty_lines_to_a_page(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    for minute in 0..51 {
        let when = format!("2026-03-01T10:{minute:02}:00Z");
        entry(dataset, Some(&people.colleague), Action::Open, None, &when).await?;
    }

    let first = entries(&app, &people.owner, dataset, "").await;
    assert_eq!(first["data"].as_array().map(Vec::len), Some(50));
    assert_eq!(first["data"][0]["at"], "2026-03-01T10:50:00Z");
    assert!(first["next_page_url"].as_str().is_some(), "{first}");

    let second = entries(&app, &people.owner, dataset, "?page=2").await;
    assert_eq!(second["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(second["data"][0]["at"], "2026-03-01T10:00:00Z");
    assert_eq!(second["next_page_url"], Value::Null);

    for page in ["?page=0", "?page=x", "?page=-1", "?page=18446744073709551615"] {
        entries(&app, &people.owner, dataset, page).await;
    }

    Ok(())
}

#[laravel::test]
async fn the_pieces_of_one_download_on_one_day_are_one_line(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    let person = Some(&people.colleague);
    entry(dataset, person, Action::Download, Some(0), "2026-03-01T09:00:00Z").await?;
    entry(dataset, person, Action::Download, Some(100), "2026-03-01T11:00:00Z").await?;
    entry(dataset, person, Action::Download, Some(200), "2026-03-02T09:00:00Z").await?;

    let seen = entries(&app, &people.owner, dataset, "").await;
    let times: Vec<&Value> = seen["data"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|row| &row["at"])
        .collect();
    assert_eq!(times, ["2026-03-02T09:00:00Z", "2026-03-01T11:00:00Z"]);

    Ok(())
}

#[laravel::test]
async fn the_way_in_and_an_attached_file_have_lines_of_their_own(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    let person = Some(&people.colleague);
    entry(dataset, person, Action::Download, Some(0), "2026-03-01T09:00:00Z").await?;
    let mut script = entry(dataset, person, Action::Download, Some(0), "2026-03-01T10:00:00Z").await?;
    update!(script { through: Way::Script }).await?;
    let mut attached = entry(dataset, person, Action::Download, Some(0), "2026-03-01T11:00:00Z").await?;
    update!(attached {
        attachment_id: laravel::str::uuid7()
    })
    .await?;

    let seen = entries(&app, &people.owner, dataset, "").await;
    let lines: Vec<Value> = seen["data"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|row| json!([row["through"], row["attached"], row["attachment"], row["times"]]))
        .collect();
    assert_eq!(
        lines,
        [
            json!(["browser", true, null, 1]),
            json!(["script", false, null, 1]),
            json!(["browser", false, null, 1]),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn guests_are_a_number_for_each_day(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    for hour in ["08", "09", "10"] {
        let when = format!("2026-03-01T{hour}:00:00Z");
        entry(dataset, None, Action::Open, None, &when).await?;
    }
    // Two downloads, one of them in two pieces.
    entry(dataset, None, Action::Download, Some(0), "2026-03-01T11:00:00Z").await?;
    entry(dataset, None, Action::Download, Some(100), "2026-03-01T11:01:00Z").await?;
    entry(dataset, None, Action::Download, Some(0), "2026-03-01T12:00:00Z").await?;
    // Only the rest of one that started the day before.
    entry(dataset, None, Action::Download, Some(100), "2026-03-02T00:00:01Z").await?;

    let seen = entries(&app, &people.owner, dataset, "").await;
    let lines: Vec<Value> = seen["data"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|row| json!([row["guest"], row["name"], row["action"], row["times"]]))
        .collect();
    assert_eq!(
        lines,
        [
            json!([true, null, "download", 1]),
            json!([true, null, "download", 2]),
            json!([true, null, "open", 3]),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn an_account_that_is_gone_leaves_its_lines_without_a_name(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    let gone = user().await?;
    entry(dataset, Some(&gone), Action::Download, Some(0), "2026-03-01T09:00:00Z").await?;
    User::query().filter(User::id.eq(gone.id)).delete().await?;

    let seen = entries(&app, &people.owner, dataset, "").await;
    assert_eq!(seen["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(seen["data"][0]["name"], Value::Null);
    assert_eq!(seen["data"][0]["guest"], false);

    Ok(())
}

#[laravel::test]
async fn nothing_is_sent_if_the_log_cannot_be_written(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_with(&app, &people.dataset, "a.tif", std::path::Path::new(ELEVATION)).await?;
    db::query!("alter table access_logs add constraint refuse check (false) not valid")
        .statement()
        .await?;

    let response = app
        .get(format!("/versions/{}/download", version.id))
        .acting_as(&people.colleague)
        .await;
    assert_eq!(response.status(), 500);
    assert_ne!(response.bytes().len(), std::fs::metadata(ELEVATION)?.len() as usize);
    let token = tokens::issue(&people.colleague, "Script", Holder::Script, false, 30).await?;
    let response = app
        .get(format!("/api/datasets/{}", people.dataset.id))
        .token(token.plain_text())
        .await;
    assert_eq!(response.status(), 500);
    assert!(!response.text().contains("Snow depth"));
    let mut dataset = dataset_of(&people.owner).await?;
    grant(&dataset, &people.colleague, None).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    raster_version(&app, &dataset, &elevation().1).await?;
    for tool in ["get_dataset", "preview_dataset"] {
        let response = send(
            &app,
            token.plain_text(),
            "tools/call",
            json!({ "name": tool, "arguments": { "dataset_id": dataset.id } }),
        )
        .await;
        let answer: Value = response.json();
        assert!(
            answer["error"].is_object() && answer["result"].is_null(),
            "{tool}: {answer}"
        );
    }
    let response = app
        .get(format!("/datasets/{}", people.dataset.id))
        .acting_as(&people.colleague)
        .await;
    assert_eq!(response.status(), 500);
    assert!(!response.text().contains("Snow depth"));

    Ok(())
}

/// Whoever asks only for tiles, or for the state of a version, has seen the data too.
#[laravel::test]
async fn tiles_and_versions_are_written_once_an_hour_for_each_version(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let dataset = &people.dataset;
    let first = raster_version(&app, dataset, &elevation().1).await?;
    let second = raster_version(&app, dataset, &elevation().1).await?;
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);
    let tile = |version: &DatasetVersion, x: u32| format!("/versions/{}/raster/{ZOOM}/{x}/{y}", version.id);
    let lines = async || -> laravel::Result<Vec<_>> {
        let rows = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
        Ok(rows
            .iter()
            .map(|row| (row.user_id, row.version_id, row.action))
            .collect())
    };
    let line = |person: &User, version: &DatasetVersion| (Some(person.id), Some(version.id), Action::Open);

    // What shows nothing, and what the owner does, is not written.
    app.get(tile(&first, x)).acting_as(&people.owner).await.assert_ok();
    app.get(tile(&first, x))
        .acting_as(people.named("stranger"))
        .await
        .assert_not_found();
    app.request(laravel::axum::http::Method::HEAD, tile(&first, x))
        .acting_as(&people.colleague)
        .await;
    assert_eq!(lines().await?, []);

    let (a, b, c) = tokio::join!(
        app.get(tile(&first, x)).acting_as(&people.colleague),
        app.get(tile(&first, x)).acting_as(&people.colleague),
        app.get(tile(&first, x + 1)).acting_as(&people.colleague),
    );
    for answer in [a, b, c] {
        assert!(answer.status().is_success(), "{}", answer.status());
    }
    let mut expected = vec![line(&people.colleague, &first)];
    assert_eq!(lines().await?, expected);
    app.get(tile(&second, x)).acting_as(&people.colleague).await.assert_ok();
    expected.push(line(&people.colleague, &second));
    assert_eq!(lines().await?, expected);
    app.travel(61.minutes());
    app.get(tile(&second, x)).acting_as(&people.colleague).await.assert_ok();
    expected.push(line(&people.colleague, &second));
    assert_eq!(lines().await?, expected);

    // Only those who may edit can ask for the state of a version, and for the pages to change it.
    let token = tokens::issue(&people.editor, "Script", Holder::Script, false, 30).await?;
    for _ in 0..2 {
        app.get(format!("/api/versions/{}", second.id))
            .token(token.plain_text())
            .await
            .assert_ok();
    }
    expected.push(line(&people.editor, &second));
    assert_eq!(lines().await?, expected);
    app.get(format!("/versions/{}/style", second.id))
        .acting_as(&people.editor)
        .await
        .assert_ok();
    expected.push(line(&people.editor, &second));
    // A page without a version adds nothing to a visit that is written already.
    app.get(format!("/datasets/{}/edit", dataset.id))
        .acting_as(&people.editor)
        .await
        .assert_ok();
    assert_eq!(lines().await?, expected);
    app.travel(61.minutes());
    app.get(format!("/datasets/{}/edit", dataset.id))
        .acting_as(&people.editor)
        .await
        .assert_ok();
    expected.push((Some(people.editor.id), None, Action::Open));
    assert_eq!(lines().await?, expected);

    Ok(())
}

/// Their tiles only ever show public data, and there can be very many of them.
#[laravel::test]
async fn tiles_of_guests_are_not_written(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = raster_version(&app, &people.dataset, &elevation().1).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);

    app.get(format!("/versions/{}/raster/{ZOOM}/{x}/{y}", version.id))
        .await
        .assert_ok();
    assert_eq!(count().await?, 0);

    Ok(())
}

/// A map that stays open for over an hour asks for all its tiles at once.
#[laravel::test]
async fn many_tiles_at_once_write_one_line_and_all_come(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = raster_version(&app, &people.dataset, &elevation().1).await?;
    let (x, y) = tile_at(ZOOM, LONGITUDE, LATITUDE);

    let tiles = (0..40).map(|_| {
        app.get(format!("/versions/{}/raster/{ZOOM}/{x}/{y}", version.id))
            .acting_as(&people.colleague)
            .into_future()
    });
    for tile in futures_util::future::join_all(tiles).await {
        tile.assert_ok();
    }
    assert_eq!(count().await?, 1);

    Ok(())
}

/// Changing nothing answers with all the details.
#[laravel::test]
async fn an_answer_to_a_change_is_a_reading_too(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_of(&people.dataset).await?;
    let token = tokens::issue(&people.editor, "Script", Holder::Script, true, 30).await?;

    app.patch(format!("/api/datasets/{}", people.dataset.id))
        .token(token.plain_text())
        .json(json!({}))
        .await
        .assert_ok();
    let line = AccessLog::query().first_or_fail().await?;
    assert_eq!(
        (line.user_id, line.version_id, line.action),
        (Some(people.editor.id), Some(version.id), Action::Open)
    );

    app.travel(61.minutes());
    app.post(format!("/api/versions/{}/release", version.id))
        .token(token.plain_text())
        .await
        .assert_ok();
    assert_eq!(count().await?, 2);

    Ok(())
}
