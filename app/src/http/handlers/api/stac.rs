use laravel::auth::Auth;
use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Map, Value, json};

use crate::models::{AccessLog, User};
use crate::policies::Visitor;
use crate::services::shapes::Searches;
use crate::services::stac::{self, COLLECTION, GEOJSON, VERSION, Wrong, address};

const JSON: &str = "application/json";

const CONFORMS: [&str; 7] = [
    "https://api.stacspec.org/v1.0.0/core",
    "https://api.stacspec.org/v1.0.0/collections",
    "https://api.stacspec.org/v1.0.0/ogcapi-features",
    "https://api.stacspec.org/v1.0.0/item-search",
    "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/core",
    "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/geojson",
    "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/oas30",
];

const OPENAPI: &str = "application/vnd.oai.openapi+json;version=3.0";

pub async fn landing() -> Json<Value> {
    let collection = address(&format!("/collections/{COLLECTION}"));
    let search = address("/search");

    Json(json!({
        "type": "Catalog",
        "stac_version": VERSION,
        "id": "geotrove",
        "title": "Geotrove",
        "description": "The datasets that you can open. Without a token, the public ones.",
        "conformsTo": CONFORMS,
        "links": [
            { "rel": "self", "type": JSON, "href": address("") },
            { "rel": "root", "type": JSON, "href": address("") },
            { "rel": "conformance", "type": JSON, "href": address("/conformance") },
            { "rel": "data", "type": JSON, "href": address("/collections") },
            { "rel": "child", "type": JSON, "href": collection },
            { "rel": "search", "type": GEOJSON, "href": search, "method": "GET" },
            { "rel": "search", "type": GEOJSON, "href": search, "method": "POST" },
            { "rel": "service-desc", "type": OPENAPI, "href": address("/api") },
        ],
    }))
}

/// What OGC API Features asks for. `docs/api.md` says more.
pub async fn description() -> Response {
    let paths: Map<String, Value> = [
        "",
        "/conformance",
        "/collections",
        "/collections/datasets",
        "/collections/datasets/items",
        "/collections/datasets/items/{dataset}",
        "/search",
    ]
    .into_iter()
    .map(|path| {
        let mut operation = json!({ "responses": { "200": { "description": "OK" } } });
        if path.ends_with("{dataset}") {
            operation["parameters"] =
                json!([{ "name": "dataset", "in": "path", "required": true, "schema": { "type": "string" } }]);
        }
        let mut operations = json!({ "get": operation });
        if path == "/search" {
            operations["post"] = operations["get"].clone();
        }
        (format!("/api/stac{path}"), operations)
    })
    .collect();
    let document = json!({
        "openapi": "3.0.3",
        "info": { "title": "Geotrove STAC", "version": VERSION },
        "servers": [{ "url": stac::home() }],
        "paths": paths,
    });

    Response::new(document.to_string()).with_header(header::CONTENT_TYPE, OPENAPI)
}

pub async fn conformance() -> Json<Value> {
    Json(json!({ "conformsTo": CONFORMS }))
}

pub async fn collections() -> Json<Value> {
    Json(json!({
        "collections": [described_collection()],
        "links": [
            { "rel": "self", "type": JSON, "href": address("/collections") },
            { "rel": "root", "type": JSON, "href": address("") },
        ],
    }))
}

pub async fn collection() -> Json<Value> {
    Json(described_collection())
}

/// Its extent is the whole world and all time, so that it says nothing about what someone else has.
fn described_collection() -> Value {
    let own = address(&format!("/collections/{COLLECTION}"));

    json!({
        "type": "Collection",
        "stac_version": VERSION,
        "id": COLLECTION,
        "title": "Datasets",
        "description": "Rasters, vector files and tables, each with its newest released version.",
        "license": "other",
        "extent": {
            "spatial": { "bbox": [[-180, -90, 180, 90]] },
            "temporal": { "interval": [[null, null]] },
        },
        "links": [
            { "rel": "self", "type": JSON, "href": own },
            { "rel": "root", "type": JSON, "href": address("") },
            { "rel": "parent", "type": JSON, "href": address("") },
            { "rel": "items", "type": GEOJSON, "href": format!("{own}/items") },
        ],
    })
}

pub async fn items(auth: Auth<User>, searches: Inject<Searches>, request: Request) -> laravel::Result<Response> {
    let mut sent = parameters(&request).await?;
    // The address names the collection, and its items take no other filter.
    sent.retain(|name, _| ["bbox", "datetime", "limit", "token"].contains(&name.as_str()));

    found(
        &auth,
        &request.ip_network(),
        &searches,
        sent,
        &format!("/collections/{COLLECTION}/items"),
        false,
    )
    .await
}

pub async fn search(auth: Auth<User>, searches: Inject<Searches>, request: Request) -> laravel::Result<Response> {
    let sent = parameters(&request).await?;

    found(&auth, &request.ip_network(), &searches, sent, "/search", false).await
}

pub async fn search_sent(auth: Auth<User>, searches: Inject<Searches>, request: Request) -> laravel::Result<Response> {
    // Not `request.json()`, which changes texts.
    let body = request.content().or_abort(400)?;
    let Ok(sent) = serde_json::from_slice::<Map<String, Value>>(body) else {
        return Ok(refused("Send the search as a JSON object.".to_owned()));
    };
    // Only an address has lists as text.
    if ["bbox", "ids", "collections"]
        .iter()
        .any(|name| sent.get(*name).is_some_and(Value::is_string))
    {
        return Ok(refused("Send `bbox`, `ids` and `collections` as lists.".to_owned()));
    }
    if sent.get("intersects").is_some_and(Value::is_string) {
        return Ok(refused("Send `intersects` as a GeoJSON object.".to_owned()));
    }

    found(&auth, &request.ip_network(), &searches, sent, "/search", true).await
}

#[laravel::query]
struct Parameters {
    #[default]
    bbox: String,
    #[default]
    intersects: String,
    #[default]
    datetime: String,
    #[default]
    ids: String,
    #[default]
    collections: String,
    #[default]
    limit: String,
    #[default]
    token: String,
}

/// The parameters of an address. An empty one is as if it was not sent.
async fn parameters(request: &Request) -> laravel::Result<Map<String, Value>> {
    let asked = request.query::<Parameters>().await?;

    Ok([
        ("bbox", asked.bbox),
        ("intersects", asked.intersects),
        ("datetime", asked.datetime),
        ("ids", asked.ids),
        ("collections", asked.collections),
        ("limit", asked.limit),
        ("token", asked.token),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(name, value)| (name.to_owned(), value.into()))
    .collect())
}

/// A page of items, with the link to the next one.
async fn found(
    auth: &Auth<User>,
    network: &str,
    searches: &Searches,
    mut sent: Map<String, Value>,
    path: &str,
    posted: bool,
) -> laravel::Result<Response> {
    let search = match stac::search(&sent) {
        Ok(search) => search,
        Err(wrong) => return Ok(refused(wrong)),
    };
    let page = match stac::page(Visitor::of(auth).await?, network, search, searches).await? {
        Ok(page) => page,
        Err(wrong) => return Ok(refused(wrong)),
    };

    let own = address(path);
    // The address of this page, which a search by `POST` has none of.
    let this = if posted || sent.is_empty() {
        own.clone()
    } else {
        format!("{own}?{}", query(&sent))
    };
    let mut links = vec![
        json!({ "rel": "root", "type": JSON, "href": address("") }),
        json!({ "rel": "self", "type": GEOJSON, "href": this }),
    ];
    if let Some(token) = page.next {
        sent.insert("token".to_owned(), token.into());
        links.push(if posted {
            json!({ "rel": "next", "type": GEOJSON, "method": "POST", "href": own, "body": sent })
        } else {
            json!({ "rel": "next", "type": GEOJSON, "method": "GET", "href": format!("{own}?{}", query(&sent)) })
        });
    }

    Ok(geojson(&json!({
        "type": "FeatureCollection",
        "numberMatched": page.matched,
        "numberReturned": page.items.len(),
        "features": page.items,
        "links": links,
    })))
}

/// The parameters of an address, which are all text.
fn query(sent: &Map<String, Value>) -> String {
    let parameters: Vec<_> = sent
        .iter()
        .filter_map(|(name, value)| Some((name, value.as_str()?)))
        .map(|(name, value)| {
            let value = percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC);
            format!("{name}={value}")
        })
        .collect();

    parameters.join("&")
}

pub async fn item(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Response> {
    let visitor = Visitor::of(&auth).await?;
    let Some((dataset, item, version_id)) = stac::item(&visitor, id).await? else {
        // As for a dataset that does not exist.
        return Err(laravel::abort(404));
    };
    // `HEAD` shows nothing.
    if request.method() != Method::HEAD {
        AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version_id)).await?;
    }

    Ok(geojson(&item))
}

fn geojson(value: &Value) -> Response {
    Response::new(value.to_string()).with_header(header::CONTENT_TYPE, GEOJSON)
}

fn refused(wrong: Wrong) -> Response {
    Response::new(json!({ "code": "BadRequest", "description": wrong }).to_string())
        .with_status(400)
        .with_header(header::CONTENT_TYPE, JSON)
}
