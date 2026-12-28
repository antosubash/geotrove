use laravel::auth::Auth;
use laravel::db;
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::models::{Dataset, DatasetKind, User};
use crate::policies::Visitor;

#[laravel::input]
#[validate(anyone)]
pub struct Setting {
    open: bool,
}

/// Lets AI assistants read a dataset, or stops them. Only for the browser: no assistant may open a
/// dataset to itself.
pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let form = request.validate::<Setting>().await?;
    if form.open && dataset.kind == DatasetKind::Images {
        // No assistant gets a photo, so there is nothing to allow.
        invalid!(open => lang::get!("Assistants cannot read collections of photos."));
    }

    let visitor = Visitor::of(&auth).await?;
    db::transaction(async |_| {
        let mut dataset = Dataset::locked_or_404(id, Dataset::managed_by(&visitor)).await?;
        update!(dataset {
            open_to_assistants: form.open
        })
        .await
    })
    .await?;

    Ok(Redirect::back())
}
