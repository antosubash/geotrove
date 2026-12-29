//! STAC lists datasets by place and time. An item is a dataset with its newest released version.
//!
//! What it lists starts from `catalog::matching`, so it never holds more than the catalog does for the same visitor. It
//! leaves out collections of photos, and datasets whose newest released version is missing or withdrawn.

use std::collections::HashMap;

use laravel::db::{self, Builder, Condition};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use serde_json::{Map, Value, json};

use super::{catalog, details};
use crate::models::{Dataset, DatasetKind, DatasetVersion};
use crate::policies::Visitor;

pub const VERSION: &str = "1.1.0";
/// The only collection, which holds every dataset.
pub const COLLECTION: &str = "datasets";
pub const GEOJSON: &str = "application/geo+json";

const DEFAULT_LIMIT: u64 = 10;
const MAX_LIMIT: u64 = 100;
/// More than any sensible list of ids, or corners of a shape.
const MAX_IDS: usize = 1000;
const MAX_POSITIONS: usize = 10_000;
const MAX_PARTS: usize = 100;

const FILE_EXTENSION: &str = "https://stac-extensions.github.io/file/v2.1.0/schema.json";
const SCIENTIFIC_EXTENSION: &str = "https://stac-extensions.github.io/scientific/v1.0.0/schema.json";

/// What is wrong with a search, in words for whoever wrote it. In English, as all of the API.
pub type Wrong = String;

/// What a search asks for, after checking.
#[derive(Default)]
pub struct Search {
    area: Option<[f64; 4]>,
    /// A GeoJSON geometry.
    shape: Option<String>,
    /// The first and last day that the time of a dataset has to touch.
    from: Option<Date>,
    to: Option<Date>,
    ids: Option<Vec<Uuid>>,
    /// The collections asked for do not include ours.
    nothing: bool,
    pub limit: u64,
    /// The last dataset of the page before.
    after: Option<(Timestamp, Uuid)>,
}

/// The parameters of a search as sent, in an address or in a body. An address has every value as text.
pub fn search(sent: &Map<String, Value>) -> Result<Search, Wrong> {
    let present = |name: &str| {
        sent.get(name)
            .filter(|value| !value.is_null() && value.as_str() != Some(""))
    };

    let limit = match present("limit") {
        None => DEFAULT_LIMIT,
        Some(value) => value
            .as_u64()
            .or_else(|| value.as_str()?.parse().ok())
            .filter(|limit| *limit >= 1)
            .ok_or_else(|| "The limit is a whole number of at least 1.".to_owned())?
            .min(MAX_LIMIT),
    };
    let area = present("bbox").map(area).transpose()?;
    let shape = present("intersects").map(shape).transpose()?;
    if area.is_some() && shape.is_some() {
        return Err("Send a box or a shape, not both.".to_owned());
    }
    let (from, to) = match present("datetime") {
        Some(value) => interval(value)?,
        None => (None, None),
    };
    let ids = present("ids")
        .map(names)
        .transpose()?
        // What is no id names no dataset.
        .map(|ids| ids.iter().filter_map(|id| id.parse().ok()).collect());
    let nothing = present("collections")
        .map(names)
        .transpose()?
        .is_some_and(|collections| !collections.iter().any(|name| name == COLLECTION));
    let after = present("token")
        .map(|value| {
            value
                .as_str()
                .and_then(|token| token.split_once('~'))
                .and_then(|(created, id)| {
                    let created: Timestamp = created.parse().ok()?;
                    stored_day(created)?;
                    Some((created, id.parse().ok()?))
                })
                .ok_or_else(|| "This page does not exist. Start the search again.".to_owned())
        })
        .transpose()?;

    Ok(Search {
        area,
        shape,
        from,
        to,
        ids,
        nothing,
        limit,
        after,
    })
}

/// A list, or one text with commas as in an address. An empty list narrows nothing elsewhere, but here it holds no name.
fn names(value: &Value) -> Result<Vec<String>, Wrong> {
    let names: Option<Vec<String>> = match value {
        Value::String(text) => Some(text.split(',').map(str::to_owned).collect()),
        Value::Array(list) => list.iter().map(|name| name.as_str().map(str::to_owned)).collect(),
        _ => None,
    };

    names
        .filter(|names| names.len() <= MAX_IDS)
        .ok_or_else(|| format!("Send at most {MAX_IDS} names in a list."))
}

/// West, south, east and north. A box may also give heights, which maps do not have.
fn area(value: &Value) -> Result<[f64; 4], Wrong> {
    let wrong = || "Enter a box as west, south, east and north in degrees.".to_owned();
    let numbers: Vec<f64> = match value {
        Value::String(text) => text.split(',').map(|number| number.trim().parse().ok()).collect(),
        Value::Array(list) => list.iter().map(Value::as_f64).collect(),
        _ => None,
    }
    .ok_or_else(wrong)?;
    let flat = match numbers[..] {
        [west, south, east, north] | [west, south, _, east, north, _] => format!("{west},{south},{east},{north}"),
        _ => return Err(wrong()),
    };

    catalog::bounds(&flat).ok_or_else(wrong)
}

/// The days that a time or an interval of RFC 3339 touches. `..` leaves one end open.
fn interval(value: &Value) -> Result<(Option<Date>, Option<Date>), Wrong> {
    let wrong = || "Enter a time such as 2024-05-31T00:00:00Z, or two of them with a slash between.".to_owned();
    let text = value.as_str().ok_or_else(wrong)?;
    let end = |part: &str| match part {
        ".." | "" => Ok(None),
        part if is_rfc3339(part) => part.parse::<Timestamp>().map(Some).map_err(|_| wrong()),
        _ => Err(wrong()),
    };
    let (from, to) = match text.split_once('/') {
        Some((from, to)) => (end(from)?, end(to)?),
        None => {
            let time = end(text)?;
            (time, time)
        }
    };
    if (from.is_none() && to.is_none()) || matches!((from, to), (Some(from), Some(to)) if to < from) {
        return Err(wrong());
    }
    let day = |time: Timestamp| stored_day(time).ok_or_else(wrong);

    Ok((from.map(day).transpose()?, to.map(day).transpose()?))
}

/// The day in UTC, unless it is before year 1, which the parser accepts and PostgreSQL does not.
fn stored_day(time: Timestamp) -> Option<Date> {
    Some(time.to_zoned_datetime(TimeZone::UTC).date()).filter(|date| date.year() >= 1)
}

/// The parser also takes forms of ISO 8601 that RFC 3339 does not have, such as `+0100` and a comma before fractions.
fn is_rfc3339(time: &str) -> bool {
    let bytes = time.as_bytes();
    let utc = matches!(bytes.last(), Some(b'Z' | b'z'));
    let offset = bytes
        .len()
        .checked_sub(6)
        .is_some_and(|start| matches!(bytes[start], b'+' | b'-') && bytes[start + 3] == b':');

    matches!(bytes.get(10), Some(b'T' | b't')) && !time.contains([',', '[']) && (utc || offset)
}

/// A GeoJSON geometry that PostGIS can read. It would fail on anything else.
fn shape(value: &Value) -> Result<String, Wrong> {
    let wrong = || "The shape is a GeoJSON geometry with longitudes and latitudes.".to_owned();
    let parsed;
    let value = match value {
        Value::String(text) => {
            parsed = serde_json::from_str::<Value>(text).map_err(|_| wrong())?;
            &parsed
        }
        value => value,
    };
    let mut left = MAX_POSITIONS;

    geometry(value, &mut left, 0)
        .map(|geometry| geometry.to_string())
        .ok_or_else(wrong)
}

/// A copy with only what was checked. PostGIS reads keys without regard to case, and takes the first that fits, so
/// anything else that was sent could reach it in place of what was checked.
fn geometry(value: &Value, left: &mut usize, depth: u8) -> Option<Value> {
    let kind = value["type"].as_str()?;
    if kind == "GeometryCollection" {
        let geometries = value["geometries"]
            .as_array()
            .filter(|list| depth == 0 && (1..=MAX_PARTS).contains(&list.len()))?;
        let geometries: Vec<_> = geometries
            .iter()
            .map(|part| geometry(part, left, depth + 1))
            .collect::<Option<_>>()?;

        return Some(json!({ "type": kind, "geometries": geometries }));
    }

    let coordinates = &value["coordinates"];
    let mut line = |value: &Value, at_least: usize| {
        value.as_array().is_some_and(|line| {
            line.len() >= at_least && line.iter().all(|position| position_of(position, left).is_some())
        })
    };
    let each = |value: &Value, check: &mut dyn FnMut(&Value) -> bool| {
        value
            .as_array()
            .is_some_and(|list| !list.is_empty() && list.iter().all(check))
    };
    let checked = match kind {
        "Point" => position_of(coordinates, left).is_some(),
        "MultiPoint" => line(coordinates, 1),
        "LineString" => line(coordinates, 2),
        "MultiLineString" => each(coordinates, &mut |part| line(part, 2)),
        "Polygon" => each(coordinates, &mut |ring| closed(ring) && line(ring, 4)),
        "MultiPolygon" => each(coordinates, &mut |polygon| {
            each(polygon, &mut |ring| closed(ring) && line(ring, 4))
        }),
        _ => false,
    };

    checked.then(|| json!({ "type": kind, "coordinates": coordinates }))
}

fn closed(ring: &Value) -> bool {
    ring.as_array().is_some_and(|ring| ring.first() == ring.last())
}

/// A longitude and latitude, maybe with a height.
fn position_of(value: &Value, left: &mut usize) -> Option<()> {
    *left = left.checked_sub(1)?;
    let numbers: Vec<f64> = value.as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
    let ([longitude, latitude] | [longitude, latitude, _]) = numbers[..] else {
        return None;
    };

    ((-180.0..=180.0).contains(&longitude) && (-90.0..=90.0).contains(&latitude)).then_some(())
}

/// Every dataset that the visitor may find here, whatever the search.
fn listable(visitor: &Visitor, area: Option<[f64; 4]>) -> Builder<Dataset> {
    catalog::matching(visitor, &catalog::Filters::within(area))
        .filter(Dataset::kind.eq(DatasetKind::Data))
        .filter(catalog::newest_where(db::raw!("withdrawn_at IS NULL").into()))
}

fn matching(visitor: &Visitor, search: &Search) -> Builder<Dataset> {
    let mut query = listable(visitor, search.area);
    if search.nothing {
        query = query.filter(Dataset::id.is_in(Vec::<Uuid>::new()));
    }
    if let Some(ids) = &search.ids {
        query = query.filter(Dataset::id.is_in(ids.clone()));
    }
    if let Some(shape) = &search.shape {
        let shape = shape.as_str();
        query = query.filter(catalog::newest_where(
            // Part by part: the parts of a collection may overlap, and for an outline without an area GEOS then fails
            // on them as a whole, or takes gigabytes.
            db::raw!(
                "EXISTS (SELECT 1 FROM ST_Dump(ST_GeomFromGeoJSON({shape})) AS part
                    WHERE ST_Intersects(footprint, part.geom))"
            )
            .into(),
        ));
    }
    if search.from.is_some() || search.to.is_some() {
        query = query.filter(during(search.from, search.to));
    }

    query
}

/// Datasets whose time, as their item gives it, shares a day with these.
fn during(from: Option<Date>, to: Option<Date>) -> Condition {
    let covers = Dataset::covers_from.is_not_null() | Dataset::covers_to.is_not_null();
    let mut told = covers.clone();
    let mut released = Vec::new();
    if let Some(to) = to {
        told &= Dataset::covers_from.le(to) | (Dataset::covers_from.is_null() & Dataset::covers_to.le(to));
        let to = to.to_string();
        released.push(db::raw!("(released_at AT TIME ZONE 'UTC')::date <= {to}::date").into());
    }
    if let Some(from) = from {
        told &= Dataset::covers_to.ge(from) | (Dataset::covers_to.is_null() & Dataset::covers_from.ge(from));
        let from = from.to_string();
        released.push(db::raw!("(released_at AT TIME ZONE 'UTC')::date >= {from}::date").into());
    }
    match released.into_iter().reduce(|all: Condition, next| all & next) {
        Some(released) => told | (!covers & catalog::newest_where(released)),
        None => told,
    }
}

/// One page of a search.
pub struct Page {
    pub items: Vec<Value>,
    /// How many fit, also those that are not on this page.
    pub matched: u64,
    /// What to send as `token` for the next page.
    pub next: Option<String>,
}

pub async fn page(visitor: &Visitor, search: &Search) -> laravel::Result<Result<Page, Wrong>> {
    // Such a shape can only be searched with after repairing it, which can take a small one minutes and gigabytes.
    if let Some(shape) = &search.shape {
        let shape = shape.as_str();
        let valid = db::query!("SELECT ST_IsValid(ST_GeomFromGeoJSON({shape}))")
            .scalar::<bool>()
            .await?;
        if valid != Some(true) {
            return Ok(Err("The shape is not valid. It may cross or overlap itself.".to_owned()));
        }
    }
    let matched = matching(visitor, search).count().await?;
    let mut query = matching(visitor, search);
    if let Some((created, id)) = search.after {
        query = query.filter(Dataset::created_at.lt(created) | (Dataset::created_at.eq(created) & Dataset::id.gt(id)));
    }
    // One more says whether there is a next page.
    let mut datasets = query
        .limit(search.limit + 1)
        .get()
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    let limit = usize::try_from(search.limit)?;
    let more = datasets.len() > limit;
    datasets.truncate(limit);
    let next = datasets
        .last()
        .filter(|_| more)
        .map(|last| format!("{}~{}", last.created_at, last.id));

    Ok(Ok(Page {
        items: items(&datasets).await?,
        matched,
        next,
    }))
}

/// The item of one dataset and the id of its version, if the visitor gets one.
pub async fn item(visitor: &Visitor, id: Uuid) -> laravel::Result<Option<(Dataset, Value, Uuid)>> {
    let Some(dataset) = listable(visitor, None).filter(Dataset::id.eq(id)).first().await? else {
        return Ok(None);
    };
    let Some(version) = DatasetVersion::newest_shown(dataset.id).await? else {
        return Ok(None);
    };
    let item = items(std::slice::from_ref(&dataset)).await?.pop();

    Ok(item.map(|item| (dataset, item, version.id)))
}

#[derive(db::FromRow)]
struct Outline {
    id: Uuid,
    geometry: Option<String>,
    west: Option<f64>,
    south: Option<f64>,
    east: Option<f64>,
    north: Option<f64>,
}

/// The items of datasets that `matching` has found, in their order.
async fn items(datasets: &[Dataset]) -> laravel::Result<Vec<Value>> {
    if datasets.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<_> = datasets.iter().map(|dataset| dataset.id).collect();
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.is_in(ids) & DatasetVersion::shown())
        .order_by(DatasetVersion::number.asc())
        .get()
        .await?;
    // The newest of each dataset comes last, and so stays. One that was withdrawn a moment ago drops out.
    let mut newest: HashMap<_, _> = versions
        .into_iter()
        .map(|version| (version.dataset_id, version))
        .collect();
    newest.retain(|_, version| version.withdrawn_at.is_none());
    if newest.is_empty() {
        return Ok(Vec::new());
    }

    // Not through the model, which does not have the footprint.
    let outlines: HashMap<_, _> = db::table("dataset_versions")
        .select(["id"])
        .add_select([
            db::raw!("ST_AsGeoJSON(footprint)").alias("geometry"),
            db::raw!("ST_XMin(footprint)").alias("west"),
            db::raw!("ST_YMin(footprint)").alias("south"),
            db::raw!("ST_XMax(footprint)").alias("east"),
            db::raw!("ST_YMax(footprint)").alias("north"),
        ])
        .filter(DatasetVersion::id.is_in(newest.values().map(|version| version.id).collect::<Vec<_>>()))
        .get::<Outline>()
        .await?
        .into_iter()
        .map(|outline| (outline.id, outline))
        .collect();

    datasets
        .iter()
        .filter_map(|dataset| Some((dataset, newest.get(&dataset.id)?)))
        .map(|(dataset, version)| described(dataset, version, outlines.get(&version.id)))
        .collect()
}

/// The address of the app. Not from the request, where a visitor can name any host.
pub fn home() -> String {
    laravel::config().app.url.trim_end_matches('/').to_owned()
}

/// The address of STAC itself, or of something below it.
pub fn address(path: &str) -> String {
    format!("{}/api/stac{path}", home())
}

fn described(dataset: &Dataset, version: &DatasetVersion, outline: Option<&Outline>) -> laravel::Result<Value> {
    let released = version
        .released_at
        .map(|time| time.to_zoned_datetime(TimeZone::UTC).date())
        .ok_or_else(|| laravel::Error::msg("a shown version has no release"))?;
    // An item needs a time. Whole days, so that a search by time and the item agree.
    let from = dataset.covers_from.or(dataset.covers_to).unwrap_or(released);
    let to = dataset.covers_to.or(dataset.covers_from).unwrap_or(released);

    let mut properties = json!({
        "title": dataset.title,
        "license": spdx(&dataset.licence),
        // As the owner wrote it, because most licences have no SPDX name.
        "geotrove:licence": dataset.licence,
        "datetime": null,
        "start_datetime": format!("{from}T00:00:00Z"),
        "end_datetime": format!("{to}T23:59:59Z"),
        "created": dataset.created_at,
        "updated": dataset.updated_at,
    });
    if !dataset.description.is_empty() {
        properties["description"] = dataset.description.as_str().into();
    }
    let keywords = details::entries(&dataset.keywords);
    if !keywords.is_empty() {
        properties["keywords"] = keywords.into();
    }
    let mut extensions = vec![FILE_EXTENSION];
    // The extension asks for four characters after `10.`, which a few stored ones do not have.
    let doi = dataset.source_doi.as_deref().filter(|doi| {
        doi.strip_prefix("10.")
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(registrant, _)| {
                registrant.len() >= 4 && registrant.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
    });
    if let Some(doi) = doi {
        extensions.push(SCIENTIFIC_EXTENSION);
        properties["sci:doi"] = doi.into();
    }

    let mut asset = json!({
        "href": format!("{}/api/versions/{}/download", home(), version.id),
        "type": media_type(&version.original_name),
        "title": version.original_name,
        "roles": ["data"],
        "file:size": version.size_bytes,
    });
    if let Some(checksum) = &version.checksum {
        // A multihash: SHA-256, 32 bytes long.
        asset["file:checksum"] = format!("1220{checksum}").into();
    }

    let own = address(&format!("/collections/{COLLECTION}/items/{}", dataset.id));
    let collection = address(&format!("/collections/{COLLECTION}"));
    let mut item = json!({
        "type": "Feature",
        "stac_version": VERSION,
        "stac_extensions": extensions,
        "id": dataset.id,
        "collection": COLLECTION,
        "geometry": null,
        "properties": properties,
        "links": [
            { "rel": "self", "type": GEOJSON, "href": own },
            { "rel": "root", "type": "application/json", "href": address("") },
            { "rel": "parent", "type": "application/json", "href": collection },
            { "rel": "collection", "type": "application/json", "href": collection },
            { "rel": "alternate", "type": "text/html", "href": format!("{}/datasets/{}", home(), dataset.id) },
        ],
        "assets": { "original": asset },
    });
    // A file without a coordinate system has no outline.
    if let Some(Outline {
        geometry: Some(geometry),
        west: Some(west),
        south: Some(south),
        east: Some(east),
        north: Some(north),
        ..
    }) = outline
    {
        item["geometry"] = serde_json::from_str(geometry)?;
        item["bbox"] = json!([west, south, east, north]);
    }

    Ok(item)
}

/// The SPDX name, for the licences that the form offers and those that an import from Zenodo writes.
fn spdx(licence: &str) -> String {
    let creative_commons = licence.strip_prefix("CC ").or_else(|| licence.strip_prefix("CC-"));
    let named = creative_commons.is_some_and(|rest| {
        let mut parts = rest.split([' ', '-']);
        let version = parts.next_back().unwrap_or_default();
        matches!(version, "1.0" | "2.0" | "2.5" | "3.0" | "4.0")
            && matches!(
                parts.collect::<Vec<_>>()[..],
                ["BY"] | ["BY", "SA" | "NC" | "ND"] | ["BY", "NC", "SA" | "ND"]
            )
    });

    match licence {
        "CC0 1.0" | "CC0-1.0" => "CC0-1.0".to_owned(),
        "ODbL 1.0" | "ODbL-1.0" => "ODbL-1.0".to_owned(),
        _ if named => licence.replace(' ', "-"),
        _ => "other".to_owned(),
    }
}

fn media_type(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("tif" | "tiff") => "image/tiff; application=geotiff",
        Some("gpkg") => "application/geopackage+sqlite3",
        Some("geojson") => GEOJSON,
        Some("zip") => "application/zip",
        Some("csv") => "text/csv",
        Some("kml") => "application/vnd.google-earth.kml+xml",
        _ => "application/octet-stream",
    }
}
