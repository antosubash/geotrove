//! The page that shows the attribute table of a vector file.

use geotrove_tables::{Question, RowsAsked};
use laravel::auth::Auth;
use laravel::axum::http::Method;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::models::{AccessLog, Dataset, DatasetVersion, Kind, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::places::Person;
use crate::services::questions::{self, Questions};

/// Rows on one page.
const PER_PAGE: usize = 50;

/// The largest whole number that a browser reads exactly.
const EXACT: u64 = (1 << 53) - 1;

/// Something else in the address counts as left out, and shows the start of the table.
#[laravel::query]
struct Place {
    /// From 1.
    layer: Option<usize>,
    skip: Option<u64>,
    skip_columns: Option<usize>,
}

pub async fn index(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    questions: Inject<Questions>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Page> {
    let version = DatasetVersion::served_or_refused(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    let dataset = Dataset::seen_or_404(&visitor, version.dataset_id).await?;
    let layers = questions::layers(&version)?;
    questions::count_from(&auth, &request).await?;

    let place = request.query::<Place>().await?;
    let layer = place
        .layer
        .filter(|layer| (1..=layers.len()).contains(layer))
        .unwrap_or(1);
    let skip = place.skip.unwrap_or(0);
    let skip_columns = place.skip_columns.unwrap_or(0);
    let asked = RowsAsked {
        layer: Some(layer),
        skip: Some(skip),
        skip_columns: Some(skip_columns),
        limit: Some(PER_PAGE),
        ..RowsAsked::default()
    };
    let person = Person::of(&visitor, &request.ip_network());
    let mut table = questions
        .answer(files, &version, Some(&person), Question::Rows(asked))
        .await?;
    keep_exact(&mut table["rows"]);
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await?;
    }

    Ok(inertia::render(
        "datasets/rows",
        props! {
            "dataset" => json!({ "id": dataset.id, "title": dataset.title }),
            "version_id" => version.id,
            layers,
            // Only a spreadsheet makes a table with several.
            "sheets" => version.kind == Kind::Table,
            layer,
            skip,
            skip_columns,
            table,
        },
    ))
}

/// Turns whole numbers that a browser would round into texts.
fn keep_exact(value: &mut Value) {
    match value {
        Value::Array(values) => values.iter_mut().for_each(keep_exact),
        Value::Number(number) => {
            let size = number.as_i64().map(i64::unsigned_abs).or(number.as_u64());
            if size.is_some_and(|size| size > EXACT) {
                *value = Value::String(number.to_string());
            }
        }
        _ => {}
    }
}
