use laravel::auth::Auth;
use laravel::feature::{self, AnyFlag};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::models::User;
use crate::services::institute_brand::{self, MOST_PIXELS};
use crate::settings;

pub async fn index() -> laravel::Result<Page> {
    let mut rows = Vec::new();
    let mut defined: Vec<_> = feature::defined().collect();
    // First what can be changed here.
    defined.sort_by_key(|setting| !settings::is_open_to_administrators(setting.name()));
    for setting in defined {
        let name = setting.name();
        let value = feature::value(&setting).await?;
        rows.push(json!({
            "name": name,
            "title": lang::get!(&settings::title(name)),
            "description": settings::describe(name).map(|text| lang::get!(text)),
            "value": settings::shown(&setting, &value),
            "can_be_off": settings::can_be_off(name),
            "is_size": settings::is_in_bytes(name),
            "is_switch": !setting.is_rich(),
            "is_text": settings::is_text(name),
            "has_many_lines": settings::has_many_lines(name),
            "is_picture": settings::is_picture(name),
            "choices": settings::choices(name),
            "is_changeable": settings::is_open_to_administrators(name),
        }));
    }

    Ok(inertia::render("admin/settings", props! { "settings" => rows }))
}

#[laravel::input]
// `administrators_only` has already checked who asks.
#[validate(authenticated)]
pub struct Change {
    // A little more than the longest text, whose own type says how long it may be.
    #[validate(required, max_length(30_000))]
    value: String,
}

pub async fn update(
    auth: Auth<User>,
    Params(name): Params<String>,
    Valid(Change { value }): Valid<Change>,
) -> laravel::Result<Redirect> {
    let setting = changeable(&name)?;
    // Whoever turns it on is not stopped by it, so an administrator is left who can turn it off again.
    if name == "require_two_step"
        && value.trim() == "true"
        && auth
            .user()
            .await?
            .is_some_and(|user| user.signs_in_with_password_alone())
    {
        invalid!(value => lang::get!("Set up two-step sign-in for your own account first, so that you can still come here to turn this off."));
    }
    // All of them are numbers, apart from the switches, the texts and a logo.
    let text = match value.parse::<u64>() {
        _ if !setting.is_rich() || settings::is_text(&name) || settings::is_picture(&name) => value,
        _ if value == "false" && settings::can_be_off(&name) => value,
        Ok(number @ 1..) => number.to_string(),
        // The page takes sizes in MB, GB or TB, so it says nothing about whole numbers for them.
        _ if settings::is_in_bytes(&name) => invalid!(value => lang::get!("Enter a number above 0.")),
        _ => invalid!(value => lang::get!("Enter a whole number above 0.")),
    };

    match settings::store(&setting, &text).await {
        Err(error) if error.status() == 422 => {
            // Laravel names the flag first, and then says what the type of the setting says.
            let message = error.to_string();
            let reason = message.split_once("flag: ").map_or(&*message, |(_, reason)| reason);
            invalid!(value => lang::get!("This value does not work: :reason.", reason = reason));
        }
        stored => stored?,
    }

    saved(&auth, &name).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewLogo {
    // Not SVG, which can carry scripts.
    #[validate(required, mimes("png", "jpg"), max_kilobytes(2048), label = "logo")]
    value: UploadedFile,
}

pub async fn store_logo(auth: Auth<User>, Valid(form): Valid<NewLogo>) -> laravel::Result<Redirect> {
    if !institute_brand::store_logo(form.value.bytes().await?).await? {
        invalid!(value => lang::get!(
            "This picture cannot be read. Choose a PNG or JPEG of at most :max pixels on each side.",
            max = MOST_PIXELS
        ));
    }

    saved(&auth, "institute_logo").await
}

/// Gives a setting its default again.
pub async fn destroy(auth: Auth<User>, Params(name): Params<String>) -> laravel::Result<Redirect> {
    settings::reset(&changeable(&name)?).await?;

    saved(&auth, &name).await
}

fn changeable(name: &str) -> laravel::Result<AnyFlag> {
    let setting = feature::find(name).ok_or_else(|| laravel::abort(404))?;
    if !settings::is_open_to_administrators(name) {
        invalid!(value => lang::get!("This setting can only be changed on the server."));
    }

    Ok(setting)
}

async fn saved(auth: &Auth<User>, name: &str) -> laravel::Result<Redirect> {
    let own_id = auth.id().await?;
    tracing::info!(setting = name, by = own_id, "setting changed");

    Ok(Redirect::back().with("status", lang::get!("The setting is saved.")))
}
