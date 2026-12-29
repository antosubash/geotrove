use geotrove_tables::Question;
use laravel::auth::Auth;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_json::error::Category;

use crate::models::{AccessLog, Dataset, DatasetVersion, User};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::places::Person;
use crate::services::questions::{self, PlaceAsked, Questions};

/// The rows of a vector file that fit some filters.
pub async fn rows(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    questions: Inject<Questions>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let (version, asked) = asked(&auth, id, &request).await?;

    let person = Person::of(&Visitor::of(&auth).await?, &request.ip_network());
    let answer = questions
        .answer(files, &version, Some(&person), Question::Rows(asked))
        .await?;
    log(&auth, &version, &request).await?;

    Ok(Json(answer))
}

/// Counts, sums and the like of those rows.
pub async fn summary(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    questions: Inject<Questions>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let (version, asked) = asked(&auth, id, &request).await?;

    let person = Person::of(&Visitor::of(&auth).await?, &request.ip_network());
    let answer = questions
        .answer(files, &version, Some(&person), Question::Summary(asked))
        .await?;
    log(&auth, &version, &request).await?;

    Ok(Json(answer))
}

/// The values of a raster at one place.
pub async fn values(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let (version, wanted): (_, PlaceAsked) = asked(&auth, id, &request).await?;

    let (place, at) = wanted.parts();
    let answer = questions::values(files, &version, place, at).await?;
    log(&auth, &version, &request).await?;

    Ok(Json(answer))
}

/// Checks access before the question, or a wrong question would get another answer than 404.
async fn asked<T: DeserializeOwned>(
    auth: &Auth<User>,
    id: Uuid,
    request: &Request,
) -> laravel::Result<(DatasetVersion, T)> {
    let version = DatasetVersion::served_or_refused(auth, id).await?;
    questions::count_from(auth, request).await?;

    // Not `request.json()`, which trims texts: a filter may look for one that starts with a space.
    let body = request.content().or_abort(400)?;
    let asked = serde_json::from_slice(body).map_err(|error| match error.classify() {
        Category::Data => laravel::abort_with(422, format!("This question cannot be read: {error}")),
        _ => laravel::abort_with(400, "Send the question as JSON."),
    })?;

    Ok((version, asked))
}

/// Tells the owner who read the data.
async fn log(auth: &Auth<User>, version: &DatasetVersion, request: &Request) -> laravel::Result<()> {
    let visitor = Visitor::of(auth).await?;
    let dataset = Dataset::seen_or_404(&visitor, version.dataset_id).await?;

    AccessLog::opened(&visitor, Some(&request.ip_network()), &dataset, Some(version.id)).await
}
