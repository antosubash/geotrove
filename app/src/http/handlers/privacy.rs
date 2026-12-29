use laravel::feature;
use laravel::inertia::{self, Page, props};
use serde_json::json;

use crate::services::ai::Service;
use crate::settings;

pub async fn show() -> laravel::Result<Page> {
    Ok(inertia::render(
        "privacy",
        props! {
            "notice" => feature::value(settings::privacy_notice).await?,
            "ai" => Service::current().await?.map(|service| json!({
                // Guests read this page too, so it does not name a server inside the institute.
                "company": (!service.is_in_house()).then(|| service.name()),
            })),
        },
    ))
}
