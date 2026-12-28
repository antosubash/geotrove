use laravel::feature;
use laravel::inertia::{self, Page, props};

use crate::settings;

pub async fn show() -> laravel::Result<Page> {
    Ok(inertia::render(
        "privacy",
        props! { "notice" => feature::value(settings::privacy_notice).await? },
    ))
}
