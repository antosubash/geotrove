use std::pin::pin;

use geotrove_features::{Asked, BoundingBox, MOST_FEATURES};
use laravel::auth::Auth;
use laravel::axum::body::Bytes;
use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Streamed};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use serde_json::{Value, json};

use crate::models::{AccessLog, Dataset, DatasetKind, DatasetVersion, Kind, Meta, User};
use crate::policies::Visitor;
use crate::services::exports::{self, Pieces};
use crate::services::features::{self, Shapes};
use crate::services::large_files::LargeFiles;
use crate::services::places::Person;
use crate::services::stac::home;

const JSON: &str = "application/json";
const GEOJSON: &str = "application/geo+json";
const OPENAPI: &str = "application/vnd.oai.openapi+json;version=3.0";
/// Longitude and latitude, in this order.
const CRS84: &str = "http://www.opengis.net/def/crs/OGC/1.3/CRS84";
const DEFAULT_LIMIT: usize = 100;

const CONFORMS: [&str; 3] = [
    "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/core",
    "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/geojson",
    "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/oas30",
];

/// The newest released version of a dataset, with the layers whose shapes can be read.
struct Served {
    visitor: Visitor,
    dataset: Dataset,
    version: DatasetVersion,
    layers: Vec<String>,
}

impl Served {
    /// Like STAC it does not fall back to an earlier version when the newest one is withdrawn.
    async fn of(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let visitor = Visitor::of(auth).await?;
        let dataset = Dataset::seen_or_404(&visitor, id).await?;
        let newest = match DatasetVersion::newest_offered(dataset.id).await? {
            Some(newest) if dataset.kind == DatasetKind::Data => newest,
            _ => return Err(laravel::abort(404)),
        };
        let version = DatasetVersion::served_to(&visitor, newest.id).await?;
        // Only for people who may see the dataset, so these may say why there is nothing.
        if version.kind != Kind::Vector {
            return Err(laravel::abort_with(
                404,
                lang::get!("Only vector files are served as features."),
            ));
        }
        let layers = features::layers(&version)?;
        if layers.is_empty() {
            return Err(laravel::abort_with(
                404,
                lang::get!(
                    "This file was uploaded before Geotrove could serve its shapes. It has to be uploaded again."
                ),
            ));
        }

        Ok(Self {
            visitor,
            dataset,
            version,
            layers,
        })
    }

    /// The number of a layer, from 0, of its name in an address.
    fn layer(&self, name: &str) -> laravel::Result<usize> {
        let number: Option<usize> = name.parse().ok();
        number
            .filter(|number| (1..=self.layers.len()).contains(number) && number.to_string() == name)
            .map(|number| number - 1)
            .ok_or_else(|| laravel::abort(404))
    }

    /// The address of the service, or of something below it.
    fn address(&self, path: &str) -> String {
        format!("{}/api/datasets/{}/features{path}", home(), self.dataset.id)
    }

    async fn log(&self, request: &Request) -> laravel::Result<()> {
        AccessLog::opened(
            &self.visitor,
            Some(&request.ip_network()),
            &self.dataset,
            Some(self.version.id),
        )
        .await
    }

    fn collection(&self, layer: usize) -> laravel::Result<Value> {
        let own = self.address(&format!("/collections/{}", layer + 1));
        let meta = Meta::of(&self.version)?;
        let bounds = meta
            .extent()
            .ok_or_else(|| laravel::Error::msg("shapes without an extent"))?
            .bounds;

        Ok(json!({
            "id": (layer + 1).to_string(),
            "title": self.layers[layer],
            "itemType": "feature",
            "extent": { "spatial": { "bbox": [bounds], "crs": CRS84 } },
            "crs": [CRS84],
            "links": [
                { "rel": "self", "type": JSON, "href": own },
                { "rel": "items", "type": GEOJSON, "href": format!("{own}/items") },
            ],
        }))
    }
}

pub async fn landing(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Value>> {
    let served = Served::of(&auth, id).await?;

    Ok(Json(json!({
        "title": served.dataset.title,
        "description": served.dataset.description,
        "links": [
            { "rel": "self", "type": JSON, "href": served.address("") },
            { "rel": "service-desc", "type": OPENAPI, "href": served.address("/api") },
            { "rel": "conformance", "type": JSON, "href": served.address("/conformance") },
            { "rel": "data", "type": JSON, "href": served.address("/collections") },
        ],
    })))
}

pub async fn conformance(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Value>> {
    Served::of(&auth, id).await?;

    Ok(Json(json!({ "conformsTo": CONFORMS })))
}

/// What the standard asks for. Programs read the largest page from it.
pub async fn description(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    let served = Served::of(&auth, id).await?;

    let ok = json!({ "200": { "description": "OK" } });
    let in_path = |name: &str| json!({ "name": name, "in": "path", "required": true, "schema": { "type": "string" } });
    let in_query = |name: &str, schema: Value| json!({ "name": name, "in": "query", "schema": schema });
    let plain = |parameters: Value| json!({ "get": { "parameters": parameters, "responses": ok } });
    let limit = json!({ "type": "integer", "minimum": 1, "maximum": MOST_FEATURES, "default": DEFAULT_LIMIT });
    let box_of = json!({ "type": "array", "minItems": 4, "maxItems": 6, "items": { "type": "number" } });
    let document = json!({
        "openapi": "3.0.3",
        "info": { "title": served.dataset.title, "version": "1" },
        "servers": [{ "url": served.address("") }],
        "paths": {
            "/": plain(json!([])),
            "/conformance": plain(json!([])),
            "/collections": plain(json!([])),
            "/collections/{layer}": plain(json!([in_path("layer")])),
            "/collections/{layer}/items": plain(json!([
                in_path("layer"),
                in_query("limit", limit),
                in_query("bbox", box_of),
                in_query("datetime", json!({ "type": "string" })),
            ])),
            "/collections/{layer}/items/{row}": plain(json!([in_path("layer"), in_path("row")])),
        },
    });

    Ok(Response::new(document.to_string()).with_header(header::CONTENT_TYPE, OPENAPI))
}

pub async fn collections(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Value>> {
    let served = Served::of(&auth, id).await?;
    let collections: Vec<Value> = (0..served.layers.len())
        .map(|layer| served.collection(layer))
        .collect::<laravel::Result<_>>()?;

    Ok(Json(json!({
        "collections": collections,
        "links": [{ "rel": "self", "type": JSON, "href": served.address("/collections") }],
    })))
}

pub async fn collection(auth: Auth<User>, Params((id, layer)): Params<(Uuid, String)>) -> laravel::Result<Json<Value>> {
    let served = Served::of(&auth, id).await?;

    Ok(Json(served.collection(served.layer(&layer)?)?))
}

#[laravel::query]
struct Parameters {
    #[default]
    bbox: String,
    #[default]
    limit: String,
    /// Where a further page starts, and of which version it is.
    #[default]
    from: String,
    #[default]
    version: String,
}

/// What a request for a page asks. Every shape matches every time, so `datetime` changes nothing.
struct Page {
    area: Option<BoundingBox>,
    limit: usize,
    from: u64,
    version: Option<Uuid>,
}

impl Page {
    async fn of(request: &Request) -> laravel::Result<Self> {
        let known = ["bbox", "limit", "from", "version", "datetime", "f"];
        let names = request.uri().query().unwrap_or_default().split('&');
        for name in names.map(|pair| pair.split('=').next().unwrap_or_default()) {
            if !name.is_empty() && !known.contains(&name) {
                return Err(wrong("There is no such parameter."));
            }
        }
        let asked = request.query::<Parameters>().await?;

        let area = match asked.bbox.as_str() {
            "" => None,
            text => Some(bounding_box(text).ok_or_else(|| wrong("`bbox` is west,south,east,north in degrees."))?),
        };
        let limit = match asked.limit.as_str() {
            "" => DEFAULT_LIMIT,
            text => number(text)
                .map(|limit| usize::try_from(limit).unwrap_or(usize::MAX))
                .filter(|limit| *limit > 0)
                .ok_or_else(|| wrong("`limit` is a number from 1."))?,
        };
        let from = match asked.from.as_str() {
            "" => 0,
            text => text.parse().map_err(|_| wrong("Follow the link to the next page."))?,
        };
        let version = match asked.version.as_str() {
            "" => None,
            text => Some(text.parse().map_err(|_| wrong("Follow the link to the next page."))?),
        };

        Ok(Self {
            area,
            limit: limit.min(MOST_FEATURES),
            from,
            version,
        })
    }
}

/// A number of digits only, the largest there is for one that is too large.
fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().unwrap_or(u64::MAX))
}

fn wrong(message: &str) -> laravel::Error {
    laravel::abort_with(400, message.to_owned())
}

/// West, south, east, north, or those with a height after the second and the fourth, which is not looked at.
fn bounding_box(text: &str) -> Option<BoundingBox> {
    let numbers: Vec<f64> = text
        .split(',')
        .map(|number| number.trim().parse().ok().filter(|number: &f64| number.is_finite()))
        .collect::<Option<_>>()?;
    let [west, south, east, north] = match numbers[..] {
        [west, south, east, north] => [west, south, east, north],
        [west, south, _, east, north, _] => [west, south, east, north],
        _ => return None,
    };
    (south <= north).then_some([west, south, east, north])
}

pub async fn items(
    auth: Auth<User>,
    Params((id, layer)): Params<(Uuid, String)>,
    shapes: Inject<Shapes>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let served = Served::of(&auth, id).await?;
    let layer = served.layer(&layer)?;
    let page = Page::of(&request).await?;
    if page.version.is_some_and(|version| version != served.version.id) {
        return Err(laravel::abort_with(
            409,
            lang::get!("A new version of this file has been released. Start again from the first page."),
        ));
    }
    // `HEAD` shows nothing.
    if request.method() == Method::HEAD {
        return Ok(Response::new("").with_header(header::CONTENT_TYPE, GEOJSON));
    }

    let own = served.address(&format!("/collections/{}/items", layer + 1));
    let mut filter = format!("limit={}", page.limit);
    if let Some(area) = page.area {
        let area = area.map(|number| number.to_string()).join(",");
        filter = format!("{filter}&bbox={area}");
    }
    let collection = served.address(&format!("/collections/{}", layer + 1));
    let this = match request.uri().query() {
        Some(query) => format!("{own}?{query}"),
        None => own.clone(),
    };
    let version = served.version.id;
    let end = move |answer: Value| {
        let mut links = vec![
            json!({ "rel": "self", "type": GEOJSON, "href": this }),
            json!({ "rel": "collection", "type": JSON, "href": collection }),
        ];
        if let Some(next) = answer["next"].as_u64() {
            let href = format!("{own}?{filter}&from={next}&version={version}");
            links.push(json!({ "rel": "next", "type": GEOJSON, "href": href }));
        }
        let links = Value::from(links);
        Ok(Some(Bytes::from(format!(
            "],\"numberReturned\":{},\"links\":{links}}}",
            answer["returned"]
        ))))
    };
    let asked = Asked::Page {
        area: page.area,
        position: page.from,
        limit: page.limit,
    };
    let person = Person::of(&served.visitor, &request.ip_network());
    let mut pieces = shapes.start(files, &served.version, layer, asked, &person, end).await?;
    let first = features::first(&mut pieces).await?;
    served.log(&request).await?;

    let head = Bytes::from_static(b"{\"type\":\"FeatureCollection\",\"features\":[");
    Ok(send(&served, head, first, pieces))
}

pub async fn item(
    auth: Auth<User>,
    Params((id, layer, row)): Params<(Uuid, String, String)>,
    shapes: Inject<Shapes>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let served = Served::of(&auth, id).await?;
    let layer = served.layer(&layer)?;
    let row = number(&row).ok_or_else(|| laravel::abort(404))?;
    let position = features::position(&files, &served.version, layer, row).await?;
    let position = position.ok_or_else(|| laravel::abort(404))?;
    if request.method() == Method::HEAD {
        return Ok(Response::new("").with_header(header::CONTENT_TYPE, GEOJSON));
    }

    let person = Person::of(&served.visitor, &request.ip_network());
    let asked = Asked::One { position };
    let mut pieces = shapes
        .start(files, &served.version, layer, asked, &person, |_| Ok(None))
        .await?;
    // A shape that is too large to give, or lies nowhere, is as one that is not there.
    let first = features::first(&mut pieces).await?;
    let first = first.ok_or_else(|| laravel::abort(404))?;
    served.log(&request).await?;

    let collection = served.address(&format!("/collections/{}", layer + 1));
    let links = json!([
        { "rel": "self", "type": GEOJSON, "href": format!("{collection}/items/{row}") },
        { "rel": "collection", "type": JSON, "href": collection },
    ]);
    // The feature is an object, to which this adds its links in front.
    let head = Bytes::from(format!("{{\"links\":{links},"));
    Ok(send(&served, head, Some(first.slice(first.len().min(1)..)), pieces))
}

/// Sends the pieces as they come, with access checked as for an export.
fn send(served: &Served, head: Bytes, first: Option<Bytes>, pieces: Pieces) -> Response {
    let (visitor, version) = (served.visitor.clone(), served.version.id);
    Streamed::channel(move |sender| async move {
        sender.send(head).await?;
        let mut rest = pin!(exports::contents(first, pieces, visitor, version));
        while let Some(bytes) = rest.next().await {
            sender.send(bytes?).await?;
        }
        Ok(())
    })
    .content_type(GEOJSON)
    .into_response()
}
