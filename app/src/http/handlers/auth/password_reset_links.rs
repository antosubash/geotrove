use laravel::auth::{Passwords, ResetPasswordEmail};
use laravel::inertia::{self, Page};
use laravel::lang;
use laravel::mail;
use laravel::prelude::*;

use crate::http::handlers::auth::password_resets;
use crate::models::User;
use crate::services::{institute_brand, language};

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

pub async fn create() -> Page {
    inertia::render("auth/ForgotPassword", ())
}

pub async fn store(passwords: Passwords<User>, Valid(form): Valid<ForgotPassword>) -> laravel::Result<Redirect> {
    institute_brand::show_in_emails().await?;
    // `send_reset_link` would put the token in the path. All our links carry their secret in the query.
    passwords
        .send_reset_link_with(&form.email, async |user, token| {
            let url = route!(password_resets::create, token = &token, email = &form.email)?;

            mail::to(&user)
                .locale(language::of_reader(Some(&user)).await?)
                .queue(ResetPasswordEmail { url, token })
                .await
        })
        .await?;

    Ok(Redirect::back().with(
        "status",
        lang::get!("If that email has an account, we've sent it a reset link."),
    ))
}
