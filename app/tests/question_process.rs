//! Attribute tables that were made to harm the program that reads them. A broken converter could store one.
mod support;

use std::fs;
use std::num::NonZeroU32;
use std::sync::Arc;

use app::services::large_files::LargeFiles;
use app::services::tokens::{self, Holder};
use app::settings;
use arrow_array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use laravel::feature;
use laravel::testing::prelude::*;
use parquet::arrow::ArrowWriter;
use serde_json::Value;
use support::{dataset_of, user, vector};

fn table(name: &str, column: ArrayRef) -> Vec<u8> {
    let rows = RecordBatch::try_from_iter([(name, column)]).unwrap();
    let mut writer = ArrowWriter::try_new(Vec::new(), rows.schema(), None).unwrap();
    writer.write(&rows).unwrap();
    writer.into_inner().unwrap()
}

/// Reading the names of its columns needs a stack without end: each is inside the one before.
fn deep() -> Vec<u8> {
    let depth = 200_000_u32;
    let mut header = vec![0x15, 2, 0x19, 0xfc];
    let mut names = depth + 2;
    while names >= 0x80 {
        header.push((names & 0x7f) as u8 | 0x80);
        names >>= 7;
    }
    header.push(names as u8);
    header.extend([0x48, 1, b'a', 0x15, 2, 0]);
    for _ in 0..depth {
        header.extend([0x35, 0, 0x18, 1, b'a', 0x15, 2, 0]);
    }
    header.extend([0x15, 4, 0x25, 0, 0x18, 1, b'a', 0, 0x16, 0, 0x19, 0x0c, 0]);

    let size = (header.len() as u32).to_le_bytes();
    [b"PAR1", header.as_slice(), &size, b"PAR1"].concat()
}

/// A page of 1,000 numbers that says it holds two thousand million.
fn boastful() -> Vec<u8> {
    let mut file = table("n", Arc::new(Int64Array::from_iter_values(0..1000)));
    let find = |file: &[u8], part: &[u8]| file.windows(part.len()).position(|bytes| bytes == part).unwrap();
    // Its size, twice, as 8,000 bytes. The longer count takes three of them.
    let sizes = find(&file, &[0x15, 0x80, 0x7d, 0x15, 0x80, 0x7d]);
    file[sizes..sizes + 6].copy_from_slice(&[0x15, 0xfa, 0x7c, 0x15, 0xfa, 0x7c]);
    let count = find(&file, &[0x4c, 0x15, 0xd0, 0x0f]) + 2;
    file.drain(count + 100..count + 103);
    file.splice(count..count + 2, [0xfe, 0xff, 0xff, 0xff, 0x0f]);
    file
}

/// A small file, as a person could upload it, with a gigabyte of text to search.
fn long() -> Vec<u8> {
    let text = "Жы".repeat(225_000);
    table(
        "text",
        Arc::new(StringArray::from_iter_values((0..1000).map(|_| &text))),
    )
}

#[laravel::test]
async fn a_harmful_table_only_ends_its_own_question(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let token = tokens::issue(&ada, "Test", Holder::Script, false, 30).await?;
    let (dir, file) = vector::cities();
    let good = vector::vector_version(&app, &dataset_of(&ada).await?, &file).await?;
    let bad = vector::vector_version(&app, &dataset_of(&ada).await?, &file).await?;
    let ask = async |version, question: Value| {
        app.post(format!("/api/versions/{version}/rows"))
            .token(token.plain_text())
            .json(question)
            .await
    };
    let search = json!({ "column": "text", "is": "contains", "value": "zzz" });
    for (what, harmful, question, says) in [
        ("deep", deep(), json!({}), "memory"),
        ("boastful", boastful(), json!({}), "memory"),
        ("long", long(), json!({ "filters": [search] }), "2 seconds"),
    ] {
        let path = dir.path().join(what);
        fs::write(&path, harmful)?;
        app.resolve::<LargeFiles>()
            .await
            .store_file(&bad.table_key(0), &path)
            .await?;
        if what == "long" {
            feature::activate_with(settings::question_seconds, NonZeroU32::new(2).expect("not zero")).await?;
        }
        // More than there are places, so each has to become free again.
        for _ in 0..3 {
            let refused = ask(bad.id, question.clone()).await;
            assert_eq!(refused.status(), 422, "{what}: {}", refused.text());
            assert!(refused.text().contains(says), "{what}: {}", refused.text());
        }
        ask(good.id, json!({})).await.assert_ok();
    }

    // Deeper than the process can read it, but not than the app can.
    let mut value = json!(1);
    for _ in 0..123 {
        value = json!([value]);
    }
    let question = json!({ "filters": [{ "column": "name", "is": "equal", "value": value }] });
    let refused = ask(good.id, question).await;
    assert_eq!(refused.status(), 422);
    assert!(refused.text().contains("nested"), "{}", refused.text());

    Ok(())
}
