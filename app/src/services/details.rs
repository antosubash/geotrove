//! The details of a dataset as people type them: how they are checked, cleaned and stored.

use std::borrow::Cow;
use std::collections::HashSet;

use laravel::model::update;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use percent_encoding::percent_decode_str;

use crate::models::Dataset;
use crate::validation::{Doi, Lines, Storable};

/// Every field of the edit page. Its form always sends all of them.
#[laravel::input]
#[validate(anyone)]
pub struct Details {
    #[validate(required, max_length(255), Storable)]
    title: String,
    #[validate(max_length(10000), Storable)]
    description: Option<String>,
    #[validate(required, max_length(255), Storable)]
    licence: String,
    #[validate(Lines::keywords(), Storable)]
    keywords: Option<String>,
    #[validate(Lines::authors(), Storable)]
    authors: Option<String>,
    covers_from: Option<Date>,
    covers_to: Option<Date>,
    #[validate(max_length(2000), url, Storable)]
    source_url: Option<String>,
    #[validate(max_length(255), Doi, Storable)]
    source_doi: Option<String>,
}

/// Stores checked details. The caller has made sure that this person may change the dataset.
pub async fn save(dataset: &mut Dataset, form: Details) -> laravel::Result<()> {
    // Not a rule on the field: `after_or_equal` also refuses an end date when there is no start.
    if let (Some(from), Some(to)) = (form.covers_from, form.covers_to)
        && to < from
    {
        invalid!(covers_to => "The data cannot end before it starts.");
    }

    update!(dataset {
        title: form.title,
        description: form.description.unwrap_or_default(),
        licence: form.licence,
        keywords: keywords(form.keywords.as_deref().unwrap_or_default()).join("\n"),
        authors: entries(form.authors.as_deref().unwrap_or_default()).join("\n"),
        covers_from: form.covers_from,
        covers_to: form.covers_to,
        source_url: form.source_url,
        source_doi: form.source_doi.as_deref().map(|typed| doi(typed).into_owned()),
    })
    .await?;

    Ok(())
}

/// The lines that say something, without the spaces around them.
pub fn entries(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).collect()
}

/// The entries without those that only differ from an earlier one in case.
pub fn keywords(text: &str) -> Vec<&str> {
    let mut seen = HashSet::new();
    let mut words = entries(text);
    words.retain(|word| seen.insert(word.to_lowercase()));
    words
}

/// The DOI itself, when it was copied with the address or the prefix around it.
pub fn doi(typed: &str) -> Cow<'_, str> {
    if let Some(doi) = strip(typed, "doi:") {
        return doi.trim().into();
    }

    let address = strip(typed, "https://")
        .or_else(|| strip(typed, "http://"))
        .unwrap_or(typed);
    match strip(address, "doi.org/").or_else(|| strip(address, "dx.doi.org/")) {
        // An address bar shows some characters of a DOI encoded.
        Some(path) => percent_decode_str(path).decode_utf8_lossy(),
        None => typed.into(),
    }
}

/// What follows the prefix, however its letters are written.
pub(super) fn strip<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(prefix.len())?;
    start.eq_ignore_ascii_case(prefix).then_some(rest)
}
