use laravel::auth::Auth;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::models::{Dataset, DatasetKind, User};

#[laravel::input]
#[validate(anyone)]
pub struct Setting {
    open: bool,
}

/// Lets AI assistants read a dataset, or stops them. Only for the browser: no assistant may open a
/// dataset to itself.
pub async fn update(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let mut dataset = Dataset::managed_or_404(&auth, id).await?;
    let form = request.validate::<Setting>().await?;
    if form.open && dataset.kind == DatasetKind::Images {
        // Nobody but the owner gets to photos before their faces are covered.
        invalid!(open => "Assistants cannot read collections of photos yet.");
    }

    update!(dataset {
        open_to_assistants: form.open
    })
    .await?;

    Ok(Redirect::back())
}
