//! Downloads a layer of a vector file in another format than it was uploaded in.

use geotrove_tables::{ExportAsked, Format};
use laravel::auth::Auth;
use laravel::axum::body::Bytes;
use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::http::{Download, Response};
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::{Stream, try_stream};
use serde_json::{Value, json};

use crate::models::{AccessLog, Action, DatasetVersion, Meta, User};
use crate::policies::Visitor;
use crate::services::exports::{Exports, Pieces};
use crate::services::facts;
use crate::services::large_files::{LargeFiles, PART_SIZE};
use crate::services::questions;
use crate::services::usage;

#[laravel::query]
struct Which {
    /// From 1. Needed if there is more than one.
    layer: Option<usize>,
}

/// Whether shapes in this system are longitude and latitude on WGS 84, which is all that GeoJSON holds.
pub fn holds_geojson(crs: &str) -> bool {
    matches!(crs, "EPSG:4326" | "EPSG:4979" | "OGC:CRS84" | "OGC:CRS84h")
}

/// What the page offers for each layer that has a table, in their order.
pub fn offered(version: &DatasetVersion) -> Vec<Value> {
    match Meta::of(version) {
        Ok(Meta::Vector(meta)) => meta
            .layers
            .iter()
            .take(meta.tables)
            .map(|layer| json!({ "geojson": holds_geojson(&layer.source.crs) }))
            .collect(),
        _ => Vec::new(),
    }
}

pub async fn csv(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    exports: Inject<Exports>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    send(auth, id, Format::Csv, exports, files, request).await
}

pub async fn geojson(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    exports: Inject<Exports>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    send(auth, id, Format::Geojson, exports, files, request).await
}

async fn send(
    auth: Auth<User>,
    id: Uuid,
    format: Format,
    exports: Inject<Exports>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let version = DatasetVersion::served_or_refused(&auth, id).await?;
    let (kind, extension) = match format {
        Format::Csv => ("text/csv; charset=utf-8", "csv"),
        Format::Geojson => ("application/geo+json", "geojson"),
    };
    let layers = questions::layers(&version)?;
    let asked = request.query::<Which>().await?.layer;
    // Not an error of a form, which would send the browser back instead of saying what is wrong.
    let layer = questions::layer_of(&version, asked).map_err(|_| {
        laravel::abort_with(
            422,
            lang::get!("Ask for a layer from 1 to :count.", count = layers.len()),
        )
    })?;
    let Meta::Vector(meta) = Meta::of(&version)? else {
        return Err(laravel::Error::msg("a vector version has the facts of a raster"));
    };
    let crs = meta.layers.get(layer).map_or("", |layer| layer.source.crs.as_str());
    if format == Format::Geojson && !holds_geojson(crs) {
        return Err(laravel::abort_with(
            422,
            lang::get!(
                "GeoJSON only holds longitude and latitude on WGS 84, and this layer is in another system. Take CSV."
            ),
        ));
    }

    let name = file_name(&version.original_name, &layers, layer, extension);
    let headers = |response: Response| {
        response
            .with_header(header::CONTENT_TYPE, kind)
            // A proxy that collects the file for a slow reader would run ahead of the access checks.
            .with_header("x-accel-buffering", "no")
    };
    if request.method() == Method::HEAD {
        return Ok(headers(Response::new("")));
    }

    questions::count_from(&auth, &request).await?;
    let visitor = Visitor::of(&auth).await?;
    let asked = ExportAsked {
        layer: Some(layer + 1),
        format,
        system: facts::crs_name(crs),
    };
    let asker = questions::asker(&auth, &request).await?;
    let is_guest = visitor.account().is_none();
    let mut pieces = exports.start(files, &version, asked, asker, is_guest).await?;
    // Whatever cannot be read at all is told before the download starts.
    let Some(Ok(first)) = pieces.recv().await else {
        return Err(laravel::abort_with(
            422,
            lang::get!("This download could not be made. Try again, or download the file as it was uploaded."),
        ));
    };

    create!(AccessLog {
        user_id: visitor.account().map(|user| user.id),
        dataset_id: version.dataset_id,
        version_id: version.id,
        action: Action::Download,
        bytes_from: Some(0),
        through: visitor.through().way(),
        token_id: visitor.token_id(),
        robot: usage::by_robot(),
    })
    .await?;

    Ok(headers(Response::new(Download::try_stream(
        name,
        contents(first, pieces, visitor, version.id),
    ))))
}

/// Sends the pieces, and checks access before each further part. A file that is not whole ends in an error, so that
/// the browser does not take it for one.
fn contents(
    first: Option<Bytes>,
    mut pieces: Pieces,
    visitor: Visitor,
    version_id: Uuid,
) -> impl Stream<Item = laravel::Result<Bytes>> + Send + 'static {
    try_stream! {
        let (mut piece, mut sent, mut checked) = (first, 0, 0);
        while let Some(bytes) = piece {
            if sent >= checked {
                DatasetVersion::still_served(&visitor, version_id).await?;
                checked += PART_SIZE;
            }
            sent += bytes.len() as u64;
            yield bytes;
            piece = pieces.recv().await.unwrap_or_else(|| Err(broke_off()))?;
        }
    }
}

fn broke_off() -> laravel::Error {
    laravel::Error::msg("the export broke off")
}

/// The name of the uploaded file, with the layer if there are several, and the new ending.
fn file_name(original: &str, layers: &[String], layer: usize, extension: &str) -> String {
    let stem = original.strip_suffix(".zip").unwrap_or(original);
    let stem = stem.rsplit_once('.').map_or(stem, |(stem, _)| stem);
    match layers.get(layer).filter(|_| layers.len() > 1) {
        Some(name) => {
            let name = name.replace(|c: char| c == '/' || c == '\\' || c.is_control(), "_");
            format!("{stem}-{name}.{extension}")
        }
        None => format!("{stem}.{extension}"),
    }
}
