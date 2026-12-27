use std::io::{Seek, SeekFrom, Write};
use std::time::Duration;

use app::services::large_files::{LargeFiles, PART_SIZE};
use laravel::axum::body::{Body, Bytes};
use laravel::storage::aws_sdk_s3::primitives::ByteStream;
use laravel::stream;
use laravel::testing::prelude::*;

/// S3 takes no smaller part, except as the last one.
const SMALLEST_PART: usize = 5 * 1024 * 1024;

/// A path that no other test uses, because all tests share one bucket.
fn new_path() -> String {
    format!("tests/{}", laravel::str::uuid7())
}

async fn text(stream: ByteStream) -> laravel::Result<String> {
    Ok(String::from_utf8(stream.collect().await?.to_vec())?)
}

fn chunks(chunks: Vec<Result<Bytes, std::io::Error>>) -> Body {
    Body::from_stream(stream::iter(chunks))
}

#[laravel::test]
async fn parts_become_one_file_in_the_order_of_their_numbers(app: Application) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    let path = new_path();
    let upload = files.start(&path).await?;
    let first = vec![b'a'; SMALLEST_PART];

    files.store_part(&path, &upload, 2, 5, Body::from("wrong")).await?;
    files.store_part(&path, &upload, 2, 4, Body::from("last")).await?;
    let body = chunks(
        first
            .chunks(100_000)
            .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
            .collect(),
    );
    files.store_part(&path, &upload, 1, first.len() as u64, body).await?;

    let parts = files.parts(&path, &upload).await?.unwrap();
    let sizes: Vec<_> = parts.iter().map(|part| (part.number, part.size)).collect();
    assert_eq!(sizes, [(1, first.len() as u64), (2, 4)]);
    assert_eq!(files.size(&path).await?, None);

    files.complete(&path, &upload, &parts).await?;

    let size = first.len() as u64 + 4;
    assert_eq!(files.size(&path).await?, Some(size));
    assert_eq!(files.parts(&path, &upload).await?, None);
    assert_eq!(text(files.read(&path, size - 6..size - 2).await?).await?, "aala");
    assert_eq!(text(files.read(&path, size - 1..size + 10).await?).await?, "t");
    assert_eq!(text(files.read(&path, 3..3).await?).await?, "");

    Ok(())
}

#[laravel::test]
async fn a_part_that_breaks_off_or_has_another_size_is_not_stored(app: Application) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    let path = new_path();
    let upload = files.start(&path).await?;
    let lost = || std::io::Error::other("connection lost");

    for (what, body) in [
        ("broken", chunks(vec![Ok("half".into()), Err(lost())])),
        ("short", Body::from("half")),
        ("long", Body::from("more than eight")),
        ("long in pieces", chunks(vec![Ok("12345678".into()), Ok("9".into())])),
    ] {
        assert!(files.store_part(&path, &upload, 1, 8, body).await.is_err(), "{what}");
        assert_eq!(files.parts(&path, &upload).await?, Some(vec![]), "{what}");
    }

    files.abort(&path, &upload).await
}

#[laravel::test]
async fn a_part_may_arrive_slowly(app: Application) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    let path = new_path();
    let upload = files.start(&path).await?;

    let body = Body::from_stream(stream::stream! {
        yield Ok::<_, std::io::Error>(Bytes::from("slow"));
        tokio::time::sleep(Duration::from_secs(40)).await;
        yield Ok(Bytes::from("part"));
    });
    files.store_part(&path, &upload, 1, 8, body).await?;

    assert_eq!(files.parts(&path, &upload).await?.unwrap()[0].size, 8);
    files.abort(&path, &upload).await
}

#[laravel::test]
async fn more_parts_than_fit_on_one_page_are_all_listed(app: Application) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    let path = new_path();
    let upload = files.start(&path).await?;

    for number in 1..=1001 {
        files.store_part(&path, &upload, number, 1, Body::from("x")).await?;
    }

    let numbers: Vec<_> = files
        .parts(&path, &upload)
        .await?
        .unwrap()
        .iter()
        .map(|part| part.number)
        .collect();
    assert_eq!(numbers, (1..=1001).collect::<Vec<_>>());
    files.abort(&path, &upload).await
}

#[laravel::test]
async fn giving_up_an_upload_removes_it_and_can_be_repeated(app: Application) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    let path = new_path();
    let upload = files.start(&path).await?;
    files.store_part(&path, &upload, 1, 4, Body::from("part")).await?;

    files.abort(&path, &upload).await?;
    files.abort(&path, &upload).await?;

    assert_eq!(files.parts(&path, &upload).await?, None);
    assert_eq!(files.size(&path).await?, None);
    Ok(())
}

#[laravel::test]
async fn a_local_file_larger_than_one_part_is_stored(app: Application) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    let path = new_path();
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(b"first")?;
    file.seek(SeekFrom::Start(PART_SIZE - 2))?;
    file.write_all(b"border")?;

    // What a worker leaves when it is killed halfway, and the same for another file with a similar name.
    let left_behind = files.start(&path).await?;
    let longer_path = format!("{path}.other");
    let other = files.start(&longer_path).await?;

    files.store_file(&path, file.path()).await?;

    assert_eq!(files.size(&path).await?, Some(PART_SIZE + 4));
    assert_eq!(text(files.read(&path, 0..5).await?).await?, "first");
    assert_eq!(
        text(files.read(&path, PART_SIZE - 2..PART_SIZE + 4).await?).await?,
        "border"
    );
    assert_eq!(files.parts(&path, &left_behind).await?, None);
    assert_eq!(files.parts(&longer_path, &other).await?, Some(vec![]));

    files.abort(&longer_path, &other).await
}

#[laravel::test]
async fn an_empty_file_is_stored_and_a_missing_one_fails(app: Application) -> laravel::Result<()> {
    let files = app.resolve::<LargeFiles>().await;
    let path = new_path();
    let file = tempfile::NamedTempFile::new()?;

    files.store_file(&path, file.path()).await?;
    assert_eq!(files.size(&path).await?, Some(0));

    let missing = new_path();
    assert!(files.store_file(&missing, "/does/not/exist".as_ref()).await.is_err());
    assert_eq!(files.size(&missing).await?, None);
    Ok(())
}
