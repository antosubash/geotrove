use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::datasets;
use crate::models::User;
use crate::social::SignIn;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn create() -> laravel::Result<Page> {
    let institutes: Vec<_> = SignIn::all()
        .await?
        .into_iter()
        .map(|SignIn { institute, .. }| {
            let url = format!("/auth/{}/redirect", institute.system.provider());
            json!({ "name": institute.name, "url": url })
        })
        .collect();

    Ok(inertia::render("auth/Login", props! { institutes }))
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<Login>) -> laravel::Result<Redirect> {
    auth.attempt(&form.email, &form.password)
        .remember(form.remember)
        .await?;

    Ok(Redirect::intended(datasets::index, ()))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    // Else the back button could show recovery codes to the next person at this browser.
    inertia::clear_history()?;

    Ok(Redirect::to("/"))
}
