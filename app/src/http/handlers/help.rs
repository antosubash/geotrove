use laravel::feature;
use laravel::inertia::{self, Page, props};

use crate::settings;

pub async fn show() -> laravel::Result<Page> {
    let contact = feature::value(settings::help_contact).await?;

    Ok(inertia::render(
        "help",
        props! {
            "contact" => contact.as_ref().map(settings::HelpContact::text),
            "version" => env!("CARGO_PKG_VERSION"),
        },
    ))
}
