use laravel::auth::Passwords;
use laravel::auth::social::Provider;
use laravel::db::values;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::http::handlers::auth::sessions;
use crate::models::User;

#[laravel::query]
pub struct ResetLink {
    #[default]
    token: String,
    #[default]
    email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn create(Query(ResetLink { token, email }): Query<ResetLink>) -> laravel::Result<Page> {
    if token.is_empty() {
        return Err(laravel::abort(404));
    }

    Ok(inertia::render("auth/ResetPassword", props! { token, email }))
}

pub async fn store(passwords: Passwords<User>, Valid(form): Valid<ResetPassword>) -> laravel::Result<Redirect> {
    // Only the mailbox shows the token. If nobody had confirmed the address, the institute account
    // that is linked here may be someone else's. It goes first, so that a failure in between leaves no way in.
    if let Some(user) = passwords.validate(&form.email, &form.token).await? {
        User::query()
            .filter(User::id.eq(user.id) & User::email_verified_at.is_null())
            .update_values(values! {
                "provider": None::<Provider>,
                "provider_id": None::<String>,
                "staff_until": None::<Timestamp>,
            })
            .await?;
    }

    passwords.reset(&form.email, &form.token, &form.password).await?;

    Ok(redirect!(sessions::create).with("status", lang::get!("Your password has been reset.")))
}
