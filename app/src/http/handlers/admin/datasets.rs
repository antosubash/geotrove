//! What administrators do to a dataset whose address they were given. They cannot look one up, and no answer says whose it
//! is or what is in it.

use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::http::handlers::datasets;
use crate::models::User;
use crate::services::{accounts, openings, owners};
use crate::validation::Storable;

pub async fn index() -> laravel::Result<Page> {
    Ok(inertia::render("admin/datasets", props! {}))
}

#[laravel::input]
// `administrators_only` has already checked who asks.
#[validate(authenticated)]
pub struct NewOwner {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), Storable)]
    email: String,
}

pub async fn change_owner(
    admin: Authenticated<User>,
    Params(id): Params<Uuid>,
    Valid(form): Valid<NewOwner>,
) -> laravel::Result<Redirect> {
    let found = accounts::confirmed(&form.email).await?;
    let Some(person) = found.filter(|person| person.disabled_at.is_none()) else {
        invalid!(email => lang::get!("Nobody has a confirmed and working account with this address."));
    };
    owners::hand_over(&admin, id, &person).await?;

    Ok(Redirect::back().with(
        "status",
        lang::get!(
            "The dataset belongs to :name now. The old and the new owner get an email.",
            name = person.name
        ),
    ))
}

#[laravel::input]
// `administrators_only` has already checked who asks.
#[validate(authenticated)]
pub struct NewOpening {
    #[validate(required, max_length(500), Storable)]
    reason: String,
}

pub async fn open(
    admin: Authenticated<User>,
    Params(id): Params<Uuid>,
    Valid(form): Valid<NewOpening>,
) -> laravel::Result<Redirect> {
    openings::open(&admin, id, &form.reason).await?;

    Ok(redirect!(datasets::show, id))
}
