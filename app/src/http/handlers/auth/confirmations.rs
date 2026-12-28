//! Asks for the password again before something that a borrowed browser must not do.

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia;
use laravel::prelude::*;

use crate::http::handlers::account;
use crate::models::User;

#[laravel::auth::page(confirm_password)]
pub async fn create(user: Authenticated<User>) -> Response {
    // They have no password to confirm. The account page tells them so.
    if user.signs_in_only_through_institute() {
        return redirect!(account::show).into_response();
    }

    inertia::render("auth/ConfirmPassword", ()).into_response()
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
