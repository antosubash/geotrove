mod support;

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use app::models::{AccessLog, Action, DatasetVersion, Grant, Status};
use app::services::large_files::PART_SIZE;
use laravel::axum::body::{Body, BodyDataStream};
use laravel::axum::http::Method;
use laravel::model::update;
use laravel::stream::StreamExt;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use support::{
    comparable, dataset_of, delete_original, grant, open, people, user, version_of, version_with, ways_to_ask,
};
use tempfile::NamedTempFile;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const ELEVATION: &str = "../tests/data/elevation-float32.tif";

/// A little more than one part, so that a download needs two.
const TWO_PARTS: u64 = PART_SIZE + 8 * 1024 * 1024;

fn url(version: &DatasetVersion) -> String {
    format!("/versions/{}/download", version.id)
}

/// A file in which every 8 bytes hold their own position, so that a wrong byte cannot go unnoticed.
fn numbered_file(size: u64) -> laravel::Result<NamedTempFile> {
    let mut file = NamedTempFile::new()?;
    let bytes: Vec<u8> = (0..size / 8).flat_map(u64::to_le_bytes).collect();
    file.write_all(&bytes)?;

    Ok(file)
}

/// Reads to the end, and says how many bytes came, whether they were right, and whether the end was regular.
async fn read_numbered(mut body: BodyDataStream, mut start: Vec<u8>) -> (u64, bool, bool) {
    let regular = loop {
        match body.next().await {
            Some(Ok(chunk)) => start.extend_from_slice(&chunk),
            Some(Err(_)) => break false,
            None => break true,
        }
    };
    let right = start
        .as_chunks::<8>()
        .0
        .iter()
        .zip(0u64..)
        .all(|(chunk, position)| *chunk == position.to_le_bytes());

    (start.len() as u64, right, regular)
}

async fn first_chunk(body: Body) -> (BodyDataStream, Vec<u8>) {
    let mut body = body.into_data_stream();
    let first = body.next().await.unwrap().unwrap().to_vec();

    (body, first)
}

#[laravel::test]
async fn the_owner_and_colleagues_get_the_original_and_nobody_else_does(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_with(&app, &people.dataset, "elevation.tif", Path::new(ELEVATION)).await?;
    let original = std::fs::read(ELEVATION)?;

    for person in [&people.owner, &people.colleague] {
        let response = app.get(url(&version)).acting_as(person).await;
        response
            .assert_ok()
            .assert_download("elevation.tif")
            .assert_header("content-type", "image/tiff")
            .assert_header("content-length", &original.len().to_string())
            .assert_header("accept-ranges", "bytes")
            .assert_header("cache-control", "private, no-cache");
        assert!(*response.bytes() == original);
    }

    let missing = laravel::str::uuid7().to_string();
    let kinds = ways_to_ask(&app).await;
    for (who, person) in &people.refused {
        // Guests may only ask so often in a minute.
        app.travel(1.minutes());
        for headers in &kinds {
            let mut answers = Vec::new();
            for id in [&version.id.to_string(), &missing, "not-an-id"] {
                // A range must not change the answer either.
                for range in [None, Some("bytes=0-9"), Some("bytes=999999999-")] {
                    let mut request = app.get(format!("/versions/{id}/download"));
                    for (name, value) in headers {
                        request = request.header(name, value);
                    }
                    if let Some(range) = range {
                        request = request.header("range", range);
                    }
                    if let Some(person) = person {
                        request = request.acting_as(person);
                    }
                    let response = request.await;
                    assert_eq!(response.status(), 404, "{who} {id}");
                    answers.push(comparable(&response, id));
                }
            }
            assert!(answers.iter().all(|answer| *answer == answers[0]), "{who} {headers:?}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_version_that_is_not_ready_answers_409(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut version = version_of(&people.dataset).await?;

    for status in [Status::Uploading, Status::Converting, Status::Failed] {
        update!(version { status: status }).await?;
        let response = app.get(url(&version)).acting_as(&people.owner).await;
        assert_eq!(response.status(), 409);
        let response = app.get(url(&version)).acting_as(&people.colleague).await;
        response.assert_not_found();
        app.get(url(&version)).await.assert_not_found();
    }
    assert_eq!(AccessLog::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_range_gets_exactly_its_bytes(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = version_with(&app, &dataset_of(&owner).await?, "a.tif", Path::new(ELEVATION)).await?;
    let original = std::fs::read(ELEVATION)?;
    let size = original.len();

    for (range, start, end) in [
        ("bytes=100-199", 100, 200),
        ("bytes=0-0", 0, 1),
        ("bytes=100-", 100, size),
        ("bytes=-100", size - 100, size),
        ("bytes=100-999999999", 100, size),
        // Asking for more than the whole file from its end means the whole file.
        ("bytes=-999999999", 0, size),
    ] {
        let response = app.get(url(&version)).header("range", range).acting_as(&owner).await;
        assert_eq!(response.status(), 206, "{range}");
        response
            .assert_header("content-range", &format!("bytes {start}-{}/{size}", end - 1))
            .assert_header("content-length", &(end - start).to_string());
        assert!(response.bytes()[..] == original[start..end], "{range}");
    }

    for range in [
        format!("bytes={size}-"),
        "bytes=999999999-".to_owned(),
        "bytes=200-100".to_owned(),
    ] {
        let response = app.get(url(&version)).header("range", &range).acting_as(&owner).await;
        assert_eq!(response.status(), 416, "{range}");
        response.assert_header("content-range", &format!("bytes */{size}"));
    }

    // The standard lets a server send the whole file for these.
    for range in ["bytes=0-1,5-6", "bytes=x-", "lines=1-2", "bytes="] {
        let response = app.get(url(&version)).header("range", range).acting_as(&owner).await;
        assert_eq!(response.status(), 200, "{range}");
        assert_eq!(response.bytes().len(), size, "{range}");
    }

    Ok(())
}

#[laravel::test]
async fn a_download_continues_only_with_the_same_file(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = version_with(&app, &dataset, "a.tif", Path::new(ELEVATION)).await?;

    let first = app.get(url(&version)).acting_as(&owner).await;
    let etag = first.header("etag").unwrap().to_owned();
    assert!(etag.starts_with('"') && etag.ends_with('"'), "{etag}");

    for (if_range, status) in [
        (etag.as_str(), 206),
        ("\"another\"", 200),
        // Neither a weak tag nor a date proves that the bytes are the same.
        (&format!("W/{etag}"), 200),
        ("Sat, 26 Dec 2026 10:00:00 GMT", 200),
    ] {
        let response = app
            .get(url(&version))
            .header("range", "bytes=100-199")
            .header("if-range", if_range)
            .acting_as(&owner)
            .await;
        assert_eq!(response.status(), status, "{if_range}");
        assert_eq!(response.header("etag"), Some(etag.as_str()));
        let length = if status == 206 { 100 } else { first.bytes().len() };
        assert_eq!(response.bytes().len(), length, "{if_range}");
    }

    Ok(())
}

#[laravel::test]
async fn the_file_keeps_its_name(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = version_with(&app, &dataset, "Größe 2020.tif", Path::new(ELEVATION)).await?;

    app.get(url(&version))
        .acting_as(&owner)
        .await
        .assert_download("Größe 2020.tif")
        .assert_header_contains("content-disposition", "filename*=UTF-8''Gr%C3%B6%C3%9Fe%202020.tif");

    Ok(())
}

#[laravel::test]
async fn each_download_is_logged_once(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_with(&app, &people.dataset, "a.tif", Path::new(ELEVATION)).await?;

    let ask = |method: Method, range: Option<&str>| {
        let request = app.request(method, url(&version));
        match range {
            Some(range) => request.header("range", range),
            None => request,
        }
        .acting_as(&people.colleague)
    };
    ask(Method::GET, None).await.assert_ok();
    assert_eq!(ask(Method::GET, Some("bytes=100-199")).await.status(), 206);
    // These send nothing of the file.
    ask(Method::HEAD, None).await.assert_ok();
    assert_eq!(ask(Method::GET, Some("bytes=999999999-")).await.status(), 416);
    app.get(url(&version)).await.assert_not_found();

    let rows = AccessLog::query().order_by(AccessLog::id.asc()).get().await?;
    let seen: Vec<_> = rows
        .iter()
        .map(|row| (row.user_id, row.dataset_id, row.version_id, row.action, row.bytes_from))
        .collect();
    let row = |from| {
        (
            Some(people.colleague.id),
            people.dataset.id,
            Some(version.id),
            Action::Download,
            Some(from),
        )
    };
    assert_eq!(seen, [row(0), row(100)]);

    Ok(())
}

#[laravel::test]
async fn a_file_that_is_missing_in_storage_is_an_error_and_not_an_empty_file(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let mut version = version_of(&dataset_of(&owner).await?).await?;
    update!(version {
        original_key: format!("tests/{}", version.id)
    })
    .await?;

    let response = app.get(url(&version)).acting_as(&owner).await;
    assert_eq!(response.status(), 500);
    assert_eq!(AccessLog::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_download_stops_after_the_part_in_which_access_ends(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let colleague = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = version_with(&app, &dataset, "a.tif", numbered_file(TWO_PARTS)?.path()).await?;
    let granted = grant(&dataset, &colleague, None).await?;

    let response = open(&app, &colleague, &url(&version)).await;
    assert_eq!(response.status(), 200);
    let (body, first) = first_chunk(response.into_body()).await;
    Grant::query().filter(Grant::id.eq(granted.id)).delete().await?;

    let seen = read_numbered(body, first).await;
    delete_original(&version).await?;
    assert_eq!(seen, (PART_SIZE, true, false));

    Ok(())
}

#[laravel::test]
async fn a_download_stops_after_the_part_in_which_the_version_is_withdrawn(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_with(&app, &people.dataset, "a.tif", numbered_file(TWO_PARTS)?.path()).await?;

    let response = open(&app, &people.colleague, &url(&version)).await;
    assert_eq!(response.status(), 200);
    let (body, first) = first_chunk(response.into_body()).await;
    app.post(format!("/versions/{}/withdraw", version.id))
        .acting_as(&people.owner)
        .await
        .assert_redirect_to("/");

    let seen = read_numbered(body, first).await;
    delete_original(&version).await?;
    assert_eq!(seen, (PART_SIZE, true, false));

    Ok(())
}

#[laravel::test]
async fn a_download_stops_when_the_account_behind_it_ends(app: Application) -> laravel::Result<()> {
    let dataset = dataset_of(&user().await?).await?;
    let version = version_with(&app, &dataset, "a.tif", numbered_file(TWO_PARTS)?.path()).await?;

    let mut seen = Vec::new();
    for removed in [true, false] {
        let mut colleague = user().await?;
        grant(&dataset, &colleague, None).await?;
        let response = open(&app, &colleague, &url(&version)).await;
        assert_eq!(response.status(), 200);
        let (body, first) = first_chunk(response.into_body()).await;
        if removed {
            colleague.delete().await?;
        } else {
            // The grant stays, so this shows that the account itself is loaded again.
            update!(colleague {
                email_verified_at: None::<Timestamp>
            })
            .await?;
        }
        seen.push(read_numbered(body, first).await);
    }

    delete_original(&version).await?;
    assert_eq!(seen, [(PART_SIZE, true, false); 2]);

    Ok(())
}

/// Longer than the 30 seconds that Laravel gives a handler.
#[laravel::test]
async fn a_slow_reader_gets_the_whole_file(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let version = version_with(&app, &dataset, "a.tif", numbered_file(TWO_PARTS)?.path()).await?;

    let response = open(&app, &owner, &url(&version)).await;
    let (body, first) = first_chunk(response.into_body()).await;
    tokio::time::sleep(Duration::from_secs(40)).await;

    let seen = read_numbered(body, first).await;
    delete_original(&version).await?;
    assert_eq!(seen, (TWO_PARTS, true, true));

    Ok(())
}

/// Passes connections on to the storage, and cuts each one after it has answered 20 MiB.
async fn flaky_storage(cuts: Arc<AtomicUsize>) -> laravel::Result<String> {
    let storage = std::env::var("AWS_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:8333".to_owned());
    let storage = storage.trim_start_matches("http://").to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = format!("http://{}", listener.local_addr()?);

    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let (storage, cuts) = (storage.clone(), cuts.clone());
            tokio::spawn(async move {
                let server = TcpStream::connect(storage).await?;
                let (mut from_client, mut to_client) = client.into_split();
                let (from_server, mut to_server) = server.into_split();
                let upload = tokio::spawn(async move { tokio::io::copy(&mut from_client, &mut to_server).await });
                let limit = 20 * 1024 * 1024;
                if tokio::io::copy(&mut from_server.take(limit), &mut to_client).await? == limit {
                    cuts.fetch_add(1, Ordering::Relaxed);
                }
                upload.abort();
                to_client.shutdown().await
            });
        }
    });

    Ok(address)
}

#[laravel::test]
async fn a_download_survives_a_storage_that_drops_connections() -> laravel::Result<()> {
    let cuts = Arc::new(AtomicUsize::new(0));
    let app = app::testing::configure()
        .with_env("AWS_ENDPOINT", flaky_storage(cuts.clone()).await?)
        .create();

    app.scope(async || {
        let owner = user().await?;
        let dataset = dataset_of(&owner).await?;
        let version = version_with(&app, &dataset, "a.tif", numbered_file(TWO_PARTS)?.path()).await?;

        let response = open(&app, &owner, &url(&version)).await;
        let body = response.into_body().into_data_stream();
        let seen = read_numbered(body, Vec::new()).await;
        delete_original(&version).await?;
        assert_eq!(seen, (TWO_PARTS, true, true));
        assert!(cuts.load(Ordering::Relaxed) >= 3);

        Ok(())
    })
    .await
}
