use laravel::auth::{Auth, EmailVerification};
use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Page};
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::auth::verifications;
use crate::models::User;
use crate::services::institute_brand;
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct Registration {
    #[validate(required, max_length(255), Storable)]
    name: String,
    // Lower case, so that sharing with an address finds one account however it is typed.
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn create() -> Page {
    inertia::render("auth/Register", ())
}

pub async fn store(
    auth: Auth<User>,
    verification: EmailVerification<User>,
    Valid(form): Valid<Registration>,
) -> laravel::Result<Redirect> {
    let created = create!(User {
        name: &form.name,
        email: &form.email,
        password: &form.password,
    })
    .await;

    let user = match created {
        Ok(user) => user,
        // Someone registered the same address after the form was checked.
        Err(error) if db::is_unique_violation(&error) => {
            invalid!(email => lang::get!("The email has already been taken."));
        }
        Err(error) => return Err(error),
    };

    auth.login(&user).await?;

    institute_brand::show_in_emails().await?;
    verification.send_link(&user).await?;

    Ok(redirect!(verifications::create))
}
