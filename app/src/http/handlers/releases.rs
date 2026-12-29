use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{DatasetVersion, User};
use crate::policies::Visitor;
use crate::services::versions;
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct Release {
    /// While someone has to review what goes to everyone: the owner sends the version to them.
    #[serde(default)]
    review: bool,
    #[validate(max_length(1000), Storable)]
    review_note: Option<String>,
}

/// Gives a version that was looked at to everyone who sees the dataset, or sends it to those who look at it first.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    let version = DatasetVersion::editable_or_404(&auth, id).await?;
    let form = request.validate::<Release>().await?;
    let visitor = Visitor::of(&auth).await?;
    if form.review {
        versions::send_for_release(&visitor, &version, form.review_note.as_deref()).await?;
    } else {
        versions::release(&visitor, &version).await?;
    }

    Ok(Redirect::back())
}
