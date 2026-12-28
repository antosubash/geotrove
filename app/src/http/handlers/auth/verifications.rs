use laravel::auth::{EmailVerification, InvalidVerificationLink, MustVerifyEmail};
use laravel::inertia::{self, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::http::handlers::datasets;
use crate::models::User;
use crate::services::institute_brand;

#[laravel::auth::page(verification_notice)]
pub async fn create(user: Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(datasets::index, ()).into_response();
    }

    inertia::render("auth/VerifyEmail", props! { "email" => &user.email }).into_response()
}

pub async fn store(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(datasets::index, ()));
    }

    institute_brand::show_in_emails().await?;
    verification.send_link(&user).await?;

    Ok(Redirect::back().with("status", lang::get!("We've sent you a new link.")))
}

#[laravel::auth::page(verify_email)]
pub async fn show(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if let Err(error) = verification.verify().await {
        if error.is::<InvalidSignature>() || error.is::<InvalidVerificationLink>() {
            return Ok(redirect!(create).with(
                "status",
                lang::get!("That link has expired or is not valid. Ask for a new one."),
            ));
        }

        return Err(error);
    }

    Ok(Redirect::intended(datasets::index, ()).with("status", lang::get!("Your email address is confirmed.")))
}
