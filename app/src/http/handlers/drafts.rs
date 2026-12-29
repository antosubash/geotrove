use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{Dataset, User};
use crate::policies::Visitor;
use crate::services::ai::Service;
use crate::services::drafts::{self, Draft};

/// Drafts the details of a dataset for whoever may edit it. The page fills them into its form, and only that is stored.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Json<Draft>> {
    let dataset = Dataset::editable_or_404(&auth, id).await?;
    let Some(service) = Service::current().await? else {
        return Err(laravel::abort(404));
    };
    let visitor = Visitor::of(&auth).await?;
    let person = visitor.account().ok_or_else(|| laravel::abort(404))?;

    Ok(Json(drafts::write(&service, &visitor, person, &dataset).await?))
}
