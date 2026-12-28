//! Asks for the password again before something that a borrowed browser must not do.

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::prelude::*;

use crate::http::handlers::account;
use crate::models::User;
use crate::services::accounts;

#[laravel::auth::page(confirm_password)]
pub async fn create(user: Authenticated<User>) -> laravel::Result<Response> {
    // They have no password to confirm. The account page tells them so.
    if user.signs_in_only_through_institute() {
        return Ok(redirect!(account::show).into_response());
    }

    Ok(inertia::render(
        "auth/ConfirmPassword",
        props! { "sets_up_two_step" => accounts::must_set_up_two_step(&user).await? },
    )
    .into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Confirmation {
    #[validate(required)]
    password: Password,
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<Confirmation>) -> laravel::Result<Redirect> {
    auth.confirm_password(&form.password).await?;

    Ok(Redirect::intended(account::show, ()))
}
