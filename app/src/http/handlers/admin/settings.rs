use laravel::auth::Auth;
use laravel::feature;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::models::User;
use crate::services::sizes::readable_size;
use crate::settings;

pub async fn index() -> laravel::Result<Page> {
    let mut rows = Vec::new();
    for setting in feature::defined() {
        let name = setting.name();
        let value = feature::value(&setting).await?;
        rows.push(json!({
            "name": name,
            "description": settings::describe(name),
            "value": settings::shown(&setting, &value),
            "size": value.as_u64().map(readable_size),
            "is_switch": !setting.is_rich(),
            "is_changeable": settings::is_open_to_administrators(name),
        }));
    }

    Ok(inertia::render("admin/settings", props! { "settings" => rows }))
}

#[laravel::input]
// `administrators_only` has already checked who asks.
#[validate(authenticated)]
pub struct Change {
    /// As the command on the server takes it. Without one, the setting goes back to its default.
    #[validate(max_length(1000))]
    value: Option<String>,
}

pub async fn update(
    auth: Auth<User>,
    Params(name): Params<String>,
    Valid(input): Valid<Change>,
) -> laravel::Result<Redirect> {
    let setting = feature::find(&name).ok_or_else(|| laravel::abort(404))?;
    if !settings::is_open_to_administrators(&name) {
        invalid!(value => "This setting can only be changed on the server.");
    }

    match input.value {
        None => feature::forget(&setting).await?,
        // The message of the type itself speaks to programmers.
        Some(text) if setting.is_rich() && text.parse::<u64>().is_err() => {
            invalid!(value => "Enter a whole number of bytes, such as 1000000000 for 1 GB.");
        }
        Some(text) => match settings::store(&setting, &text).await {
            Err(error) if error.status() == 422 => invalid!(value => error.to_string()),
            stored => stored?,
        },
    }
    let own_id = auth.id().await?;
    tracing::info!(setting = name, by = own_id, "setting changed");

    Ok(Redirect::back().with("status", "The setting is saved."))
}
