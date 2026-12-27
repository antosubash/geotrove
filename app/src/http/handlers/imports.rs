use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::User;
use crate::services::imports::{self, Use};
use crate::services::sizes::readable_size;
use crate::services::uploads;
use crate::services::zenodo::{self, Record, Zenodo};
use crate::settings::UploadLimit;

#[laravel::query]
pub struct Search {
    /// An address or a DOI, as someone typed it.
    record: Option<String>,
}

/// Asks for a record, and then shows what an import would bring.
pub async fn create(
    _user: Authenticated<User>,
    Query(Search { record: typed }): Query<Search>,
    zenodo: Inject<Zenodo>,
) -> laravel::Result<Page> {
    let limit = UploadLimit::current().await?.bytes();
    let found = match typed.as_deref().map(zenodo::record_id) {
        None => Ok(None),
        Some(None) => Err("Enter the address or DOI of a record, such as 10.5281/zenodo.7254221.".to_owned()),
        Some(Some(id)) => zenodo.record(id).await.map(Some).map_err(|trouble| trouble.to_string()),
    };
    let (record, error) = match found {
        Ok(record) => (record.map(|record| shown(&record, limit)), None),
        Err(error) => (None, Some(error)),
    };

    Ok(inertia::render(
        "imports/zenodo",
        props! { typed, record, error, "max_size" => readable_size(limit) },
    ))
}

fn shown(record: &Record, max_bytes: u64) -> Value {
    let files: Vec<_> = record
        .files
        .iter()
        .map(|file| {
            json!({
                "name": file.name,
                "size": readable_size(file.size.unsigned_abs()),
                "use": match Use::of(file, max_bytes) {
                    Use::Map(..) => "map",
                    Use::Attachment => "attachment",
                    Use::TooLarge => "too_large",
                },
            })
        })
        .collect();

    json!({
        "id": record.id,
        "title": record.title,
        "authors": record.authors,
        "licence": record.licence,
        "url": record.url(),
        "files": files,
    })
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewImport {
    #[validate(required, min_value(1))]
    record: i64,
    /// The name of the file for the map.
    #[validate(required)]
    file: String,
}

pub async fn store(
    user: Authenticated<User>,
    zenodo: Inject<Zenodo>,
    Valid(form): Valid<NewImport>,
) -> laravel::Result<Redirect> {
    let limit = UploadLimit::current().await?.bytes();
    // Asked again, because the form could claim anything about the files.
    let record = match zenodo.record(form.record).await {
        Ok(record) => record,
        Err(trouble) => invalid!(record => trouble.to_string()),
    };
    // Laravel removes the spaces around a value.
    let Some(map) = record.files.iter().find(|file| file.name.trim() == form.file) else {
        invalid!(file => "This record has no such file.");
    };
    let kind = match Use::of(map, limit) {
        Use::Map(kind, extension) => (kind, extension),
        Use::TooLarge => invalid!(file => format!("Files can be at most {}", readable_size(limit))),
        Use::Attachment => invalid!(file => format!("Choose a {}", uploads::DATA_FILES)),
    };
    let others: Vec<_> = record
        .files
        .iter()
        .filter(|file| file.name != map.name && Use::of(file, limit) != Use::TooLarge)
        .collect();

    let dataset = imports::start(&user, &record, map, kind, &others).await?;

    Ok(redirect!(super::datasets::show, dataset.id))
}
