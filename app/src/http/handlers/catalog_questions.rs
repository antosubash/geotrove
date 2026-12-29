use laravel::auth::Auth;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::User;
use crate::services::ai::Service;
use crate::services::asking;
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct Question {
    #[validate(required, max_length(500), Storable)]
    question: String,
}

/// Answers a question with filters for the catalog. The page then opens the ordinary address of the catalog with them,
/// so the question is in no address, session or log.
pub async fn store(auth: Auth<User>, request: Request) -> laravel::Result<Json<Value>> {
    let Some(service) = Service::current().await? else {
        return Err(laravel::abort(404));
    };
    let asked = request.validate::<Question>().await?;
    let person = auth.user().await?.ok_or_else(|| laravel::abort(404))?;
    let found = asking::filters(&service, &person, &asked.question).await?;

    Ok(Json(json!({
        "filters": found.filters.into_iter().collect::<std::collections::BTreeMap<_, _>>(),
        "left_out": found.left_out,
    })))
}
