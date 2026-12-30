use laravel::inertia::{self, Page, props};

use super::catalog::{card, shown_for};
use crate::models::Dataset;
use crate::policies::Visitor;
use crate::services::catalog::{self, Filters};
use crate::services::showcase;

/// Two rows of tiles: enough to show what is there, and few enough to stay a start page on a phone.
const NEWEST: u64 = 6;
const PRESENTATIONS: u64 = 3;

pub async fn show() -> laravel::Result<Page> {
    // What a guest sees, also for someone who is signed in: the page shows what is open to everyone.
    let everyone = Visitor::in_browser(None);
    let datasets = catalog::matching(&everyone, &Filters::default())
        .with(Dataset::owner)
        .limit(NEWEST)
        .get()
        .await?;
    let shown = shown_for(&everyone, &datasets).await?;
    let datasets: Vec<_> = datasets.iter().map(|dataset| card(dataset, &shown, true)).collect();

    let presentations = showcase::newest(&everyone, PRESENTATIONS).await?;

    Ok(inertia::render("Welcome", props! { datasets, presentations }))
}
