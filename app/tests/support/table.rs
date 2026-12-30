//! A table: rows without places, as the converter stores it.

use std::fs::File;
use std::sync::Arc;

use app::models::{Dataset, DatasetVersion, Kind};
use app::services::large_files::LargeFiles;
use app::services::questions::PROGRAM;
use arrow_array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use laravel::model::update;
use laravel::testing::prelude::*;
use parquet::arrow::ArrowWriter;
use serde_json::json;

use super::version_of;

/// A ready table of three rows: `code`, with a zero in front and a value that a spreadsheet would run, and `people`.
pub async fn table_version(app: &Application, dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    let facts = json!({
        "layers": [{
            "name": "population",
            "source": {"rows": 3, "columns": [
                {"name": "code", "type": "String"},
                {"name": "people", "type": "Integer64"},
            ]},
        }],
        "tables": 1,
    });
    update!(version {
        kind: Kind::Table,
        meta: facts,
        original_name: "population.csv".to_owned(),
    })
    .await?;
    // Questions about the table run in the server's program, and this is a test.
    PROGRAM.get_or_init(|| env!("CARGO_BIN_EXE_geotrove-server").into());

    let columns: [(&str, ArrayRef); 2] = [
        ("code", Arc::new(StringArray::from(vec!["007", "=1+1", "040"]))),
        ("people", Arc::new(Int64Array::from(vec![5, 7, 11]))),
    ];
    let rows = RecordBatch::try_from_iter(columns).expect("columns of one length");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("table-0.parquet");
    let mut writer = ArrowWriter::try_new(File::create(&path).unwrap(), rows.schema(), None).unwrap();
    writer.write(&rows).unwrap();
    writer.close().unwrap();
    app.resolve::<LargeFiles>()
        .await
        .store_file(&version.table_key(0), &path)
        .await?;

    Ok(version)
}
