use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{DatasetVersion, User};
use crate::policies::Visitor;
use crate::services::versions;

/// Gives a version that was looked at to everyone who sees the dataset.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let version = DatasetVersion::editable_or_404(&auth, id).await?;
    versions::release(&Visitor::of(&auth).await?, &version).await?;

    Ok(Redirect::back())
}
