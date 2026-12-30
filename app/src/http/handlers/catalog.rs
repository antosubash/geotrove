use std::collections::{HashMap, HashSet};

use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidationError;
use serde_json::{Value, json};

use crate::models::{Dataset, User};
use crate::policies::Visitor;
use crate::services::ai::Service;
use crate::services::catalog::{self, Asked, Shown};

/// A page of the list.
const PER_PAGE: u64 = 20;
/// More outlines than a map can show apart would only slow it down.
const OUTLINES: u64 = 500;
/// Enough to tell datasets apart in a list.
const EXCERPT: usize = 200;

pub async fn index(auth: Auth<User>, request: Request) -> laravel::Result<Response> {
    let asked = request.query::<Asked>().await?;
    let filters = match asked.filters() {
        Ok(filters) => filters,
        // Not back to where the visitor came from: after following a wrong link that could be anywhere, also
        // the same address again. The whole catalog says what was wrong.
        Err(errors) => return Ok(redirect!(index).with_errors(errors).into_response()),
    };
    let visitor = Visitor::of(&auth).await?;

    let results = catalog::findable(&visitor, &filters)
        .with(Dataset::owner)
        .paginate(PER_PAGE)
        .await?
        .with_query_string();
    let shown = shown_for(&visitor, results.items()).await?;
    let ids: Vec<_> = results.items().iter().map(|dataset| dataset.id).collect();
    let open: HashSet<_> = Dataset::query()
        .filter(Dataset::id.is_in(ids) & Dataset::visible_to(&visitor))
        .get()
        .await?
        .into_iter()
        .map(|dataset| dataset.id)
        .collect();
    let results = results.map(|dataset| card(&dataset, &shown, open.contains(&dataset.id)));
    let choices = catalog::choices(&visitor).await?;
    // Only for those whom the route of the question lets through, and only while a provider is set.
    let is_offered = visitor
        .account()
        .is_some_and(|person| person.email_verified_at.is_some());
    let question = match Service::current().await? {
        Some(service) if is_offered => Some(json!({ "to": service.name(), "is_in_house": service.is_in_house() })),
        _ => None,
    };

    Ok(inertia::render(
        "catalog",
        props! {
            results,
            question,
            "licences" => choices.licences,
            "keywords" => choices.keywords,
            "filters" => json!({
                "q": asked.q,
                "bbox": asked.bbox,
                "from": asked.from,
                "to": asked.to,
                "kind": asked.kind,
                "keyword": asked.keyword,
                "licence": asked.licence,
                "sort": asked.sort,
            }),
        },
    )
    .into_response())
}

pub async fn outlines(auth: Auth<User>, request: Request) -> laravel::Result<Json<Value>> {
    // For the map's own requests: a wrong filter is a 422.
    let filters = request
        .query::<Asked>()
        .await?
        .filters()
        .map_err(ValidationError::Invalid)?;
    let visitor = Visitor::of(&auth).await?;

    let total = catalog::matching(&visitor, &filters).count().await?;
    let datasets = catalog::matching(&visitor, &filters)
        .filter(catalog::outlined(&visitor))
        .limit(OUTLINES)
        .get()
        .await?;
    let shown = shown_for(&visitor, &datasets).await?;

    let features: Vec<_> = datasets
        .iter()
        .filter_map(|dataset| {
            let version = shown.get(&dataset.id)?;
            Some(json!({
                "type": "Feature",
                "geometry": geometry(version.bounds?),
                "properties": {
                    "id": dataset.id,
                    "title": dataset.title,
                    "excerpt": excerpt(&dataset.description),
                    "kind": version.kind,
                },
            }))
        })
        .collect();

    Ok(Json(
        json!({ "type": "FeatureCollection", "features": features, "total": total }),
    ))
}

/// The versions that `card` takes the kind and the picture from.
pub async fn shown_for(visitor: &Visitor, datasets: &[Dataset]) -> laravel::Result<HashMap<Uuid, Shown>> {
    let ids: Vec<_> = datasets.iter().map(|dataset| dataset.id).collect();
    catalog::shown(visitor, &ids).await
}

/// The address of a small picture of a dataset, for those who may open it.
pub fn picture_of(shown: &Shown) -> Option<String> {
    // A table has no map to make a picture of.
    (!shown.withdrawn && shown.kind != "table").then(|| format!("/versions/{}/picture", shown.version))
}

/// A dataset in a list, as `DatasetList` on the pages takes it. Its owner must be loaded.
/// Whoever can only find it gets no address of a picture, because its place is not shown to them.
pub fn card(dataset: &Dataset, shown: &HashMap<Uuid, Shown>, is_open: bool) -> Value {
    let shown = shown.get(&dataset.id);

    json!({
        "id": dataset.id,
        "title": dataset.title,
        "excerpt": excerpt(&dataset.description),
        "owner": dataset.owner.name,
        "kind": shown.map(|version| &version.kind),
        "picture": shown.filter(|_| is_open).and_then(picture_of),
        "on_request": !is_open,
        "covers_from": dataset.covers_from,
        "covers_to": dataset.covers_to,
    })
}

/// A box without an area, such as that of a single point, would be a broken polygon.
fn geometry([west, south, east, north]: [f64; 4]) -> Value {
    match (west == east, south == north) {
        (true, true) => json!({ "type": "Point", "coordinates": [west, south] }),
        (false, false) => {
            let ring = [
                [west, south],
                [east, south],
                [east, north],
                [west, north],
                [west, south],
            ];
            json!({ "type": "Polygon", "coordinates": [ring] })
        }
        _ => json!({ "type": "LineString", "coordinates": [[west, south], [east, north]] }),
    }
}

fn excerpt(description: &str) -> String {
    match description.char_indices().nth(EXCERPT) {
        Some((end, _)) => format!("{}…", description[..end].trim_end()),
        None => description.to_owned(),
    }
}
