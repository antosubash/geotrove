//! The choice of a language, for guests and for people who are signed in.

use laravel::cookie::Cookie;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::User;
use crate::services::language::{COOKIE, Language};

#[laravel::input]
#[validate(anyone)]
pub struct Choice {
    #[validate(required, one_of(Language::ALL))]
    language: Language,
}

pub async fn update(user: Option<Authenticated<User>>, Valid(choice): Valid<Choice>) -> laravel::Result<Redirect> {
    let code = choice.language.code();
    if let Some(Authenticated(mut user)) = user {
        update!(user {
            locale: Some(code.to_owned())
        })
        .await?;
    }

    Ok(Redirect::back().with_cookie(Cookie::new(COOKIE, code).forever()))
}
