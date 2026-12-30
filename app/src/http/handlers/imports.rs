use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::User;
use crate::services::imports::{self, Use};
use crate::services::sizes::readable_size;
use crate::services::storage_use::Allowance;
use crate::services::zenodo::{self, File, Record, Zenodo};
use crate::services::zenodo_bundle::Shapefile;
use crate::settings::UploadLimit;

#[laravel::query]
pub struct Search {
    /// An address or a DOI, as someone typed it.
    record: Option<String>,
}

/// Asks for a record, and then shows what an import would bring.
pub async fn create(
    user: Authenticated<User>,
    Query(Search { record: typed }): Query<Search>,
    zenodo: Inject<Zenodo>,
) -> laravel::Result<Page> {
    let limit = UploadLimit::current().await?.bytes();
    let found = match typed.as_deref().map(zenodo::record_id) {
        None => Ok(None),
        Some(None) => Err(lang::get!(
            "Enter the address or DOI of a record, such as 10.5281/zenodo.7254221."
        )),
        Some(Some(id)) => zenodo.record(id).await.map(Some).map_err(|trouble| trouble.to_string()),
    };
    let storage = Allowance::of(&user).await?;
    // All files that are not too large come along, whichever becomes the map.
    let no_room = found.as_ref().ok().and_then(Option::as_ref).and_then(|record| {
        let files = imports::uses(&record.files, limit)
            .into_iter()
            .filter(|(_, becomes)| *becomes != Use::TooLarge);
        storage.no_room_for(imports::size_of(files.map(|(file, _)| file)))
    });
    let (record, error) = match found {
        Ok(record) => (record.map(|record| shown(&record, limit)), None),
        Err(error) => (None, Some(error)),
    };

    Ok(inertia::render(
        "imports/zenodo",
        props! { typed, record, error, no_room, "storage" => storage.shown(), "max_size" => readable_size(limit) },
    ))
}

/// The page chooses the first file for the map, so those that are surely map data come first. Any archive,
/// table or JSON file can be something else, and a spreadsheet most of all.
fn rank(name: &str) -> u8 {
    let ending = name
        .rsplit_once('.')
        .map_or(String::new(), |(_, ending)| ending.to_ascii_lowercase());
    match ending.as_str() {
        "tif" | "tiff" | "nc" | "gpkg" | "shp" => 0,
        "geojson" | "parquet" => 1,
        // More often a description of the data than the data.
        "xlsx" | "ods" => 3,
        _ => 2,
    }
}

fn shown(record: &Record, max_bytes: u64) -> Value {
    let mut files = imports::uses(&record.files, max_bytes);
    files.sort_by_key(|(file, becomes)| match becomes {
        Use::Map(..) => rank(&file.name),
        Use::Part | Use::Attachment | Use::TooLarge => u8::MAX,
    });
    let files: Vec<_> = files
        .into_iter()
        .map(|(file, becomes)| {
            let shapefile = match becomes {
                Use::Map(..) => Shapefile::of(file, &record.files),
                _ => None,
            };
            let size = shapefile.as_ref().map_or(file.size, Shapefile::size);
            let beside: Vec<_> = shapefile
                .iter()
                .flat_map(|shapefile| shapefile.beside.iter().map(|part| &part.name))
                .collect();
            json!({
                "name": file.name,
                "size": readable_size(size.unsigned_abs()),
                "with": (!beside.is_empty()).then_some(beside),
                "use": match becomes {
                    Use::Map(..) => "map",
                    Use::Part => "part",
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
        invalid!(file => lang::get!("This record has no such file."));
    };
    let becomes = imports::uses(&record.files, limit)
        .into_iter()
        .find(|(file, _)| file.name == map.name)
        .map(|(_, becomes)| becomes);
    let kind = match becomes {
        Some(Use::Map(kind, extension)) => (kind, extension),
        Some(Use::TooLarge) => invalid!(file => lang::get!("Files can be at most :size", size = readable_size(limit))),
        _ => {
            invalid!(file => lang::get!("Choose a GeoTIFF, NetCDF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON, CSV, Excel (.xlsx) or OpenDocument (.ods) file"))
        }
    };
    // The files of a shapefile become one original, which the import makes. It has no checksum on Zenodo.
    let shapefile = Shapefile::of(map, &record.files);
    let bundle = shapefile.as_ref().map(|shapefile| File {
        name: shapefile.name(),
        size: shapefile.size(),
        checksum: String::new(),
    });
    let parts: Vec<_> = shapefile.iter().flat_map(|shapefile| shapefile.files()).collect();
    let others: Vec<_> = record
        .files
        .iter()
        .filter(|file| file.name != map.name && !parts.iter().any(|part| part.name == file.name))
        .filter(|file| Use::of(file, limit) != Use::TooLarge)
        .collect();

    let parts: Option<Vec<&File>> = shapefile.as_ref().map(|shapefile| shapefile.files().collect());
    let original = bundle.as_ref().unwrap_or(map);
    let dataset = imports::start(&user, &record, original, kind, &others, parts.as_deref()).await?;

    Ok(redirect!(super::datasets::show, dataset.id))
}
