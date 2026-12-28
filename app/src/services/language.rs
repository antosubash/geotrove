//! The languages of the pages and emails. English is written in the code, and `lang/` holds the others.

use laravel::feature;
use laravel::model::update;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::User;
use crate::settings;

/// The cookie that keeps the choice of someone who is not signed in.
pub const COOKIE: &str = "language";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    De,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::En, Self::De];

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|language| language.code() == code)
    }
}

/// The language of this request: what the person chose, on their account or else in this browser, or else the
/// institute's.
pub async fn of_request(request: &Request) -> laravel::Result<Language> {
    let user: Option<User> = request.user().await?;
    let in_browser = request.cookie(COOKIE).and_then(|code| Language::from_code(&code));
    let on_account = user
        .as_ref()
        .and_then(|user| user.locale.as_deref())
        .and_then(Language::from_code);

    // What someone chose before they had an account or signed in stays with them, also for emails.
    if let (Some(mut user), None, Some(language)) = (user, on_account, in_browser) {
        update!(user {
            locale: Some(language.code().to_owned())
        })
        .await?;
    }

    match on_account.or(in_browser) {
        Some(language) => Ok(language),
        None => of_the_institute().await,
    }
}

async fn of_the_institute() -> laravel::Result<Language> {
    Ok(feature::value(settings::default_language)
        .await?
        .unwrap_or(Language::En))
}

/// The language of an email: its reader's, not that of whoever caused it. Nobody, for an address without an account.
pub async fn of_reader(reader: Option<&User>) -> laravel::Result<&'static str> {
    match reader
        .and_then(|user| user.locale.as_deref())
        .and_then(Language::from_code)
    {
        Some(language) => Ok(language.code()),
        None => Ok(of_the_institute().await?.code()),
    }
}
