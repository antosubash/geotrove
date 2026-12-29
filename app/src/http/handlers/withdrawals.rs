use laravel::auth::Auth;
use laravel::db;
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{Dataset, DatasetVersion, Status, User};
use crate::policies::Visitor;
use crate::services::reviews;
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct Withdrawal {
    /// Everyone who can see the dataset reads it.
    #[validate(max_length(1000), Storable)]
    reason: Option<String>,
}

/// Stops serving a version to everyone who may not edit the dataset. Its files stay as they are.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let version = DatasetVersion::managed_or_404(&auth, id).await?;
    let form = request.validate::<Withdrawal>().await?;
    if version.status != Status::Ready {
        return Err(laravel::abort_with(
            409,
            lang::get!("Only a version that is ready can be withdrawn."),
        ));
    }

    // Asking again, also at the same moment, keeps the date and the reason that people have already read.
    let not_yet = DatasetVersion::id.eq(id) & DatasetVersion::withdrawn_at.is_null();
    let visitor = Visitor::of(&auth).await?;
    db::transaction(async |_| {
        Dataset::locked_or_404(version.dataset_id, Dataset::managed_by(&visitor)).await?;
        update!(DatasetVersion::query().filter(not_yet.clone()) {
            withdrawn_at: laravel::now(),
            withdrawn_reason: &form.reason,
        })
        .await?;
        // It cannot be released now, so nobody has to look at it.
        reviews::end_for_version(id).await
    })
    .await?;

    Ok(Redirect::back())
}

pub async fn destroy(auth: Auth<User>, Params(id): Params<Uuid>) -> laravel::Result<Redirect> {
    let mut version = DatasetVersion::managed_or_404(&auth, id).await?;
    let visitor = Visitor::of(&auth).await?;
    db::transaction(async |_| {
        Dataset::locked_or_404(version.dataset_id, Dataset::managed_by(&visitor)).await?;
        update!(version {
            withdrawn_at: None,
            withdrawn_reason: None,
        })
        .await
    })
    .await?;

    Ok(Redirect::back())
}
