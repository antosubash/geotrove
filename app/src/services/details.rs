//! The details of a dataset as people type them: how they are checked, cleaned and stored.

use std::borrow::Cow;
use std::collections::HashSet;

use laravel::auth::Authorizable;
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::models::{Dataset, DatasetKind, DatasetVersion, User};
use crate::policies::{DatasetPolicy, Visitor};
use crate::services::collections;
use crate::validation::{Doi, Lines, Storable};

/// One entry per line. The page sends one text, and the API may send a list instead.
#[derive(Clone, Default, Newtype)]
pub struct Entries(String);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Sent {
            Text(String),
            List(Vec<String>),
        }

        Ok(Self(match Sent::deserialize(input)? {
            Sent::Text(text) => text,
            Sent::List(list) => list.join("\n"),
        }))
    }
}

/// The fields that change. The edit page always sends all of them, and the API leaves out what stays.
#[laravel::input]
#[validate(anyone)]
pub struct Details {
    #[validate(required, max_length(255), Storable)]
    title: Sometimes<String>,
    #[validate(max_length(10000), Storable)]
    description: Sometimes<Option<String>>,
    #[validate(required, max_length(255), Storable)]
    licence: Sometimes<String>,
    #[validate(Lines::keywords(), Storable)]
    keywords: Sometimes<Option<Entries>>,
    #[validate(Lines::authors(), Storable)]
    authors: Sometimes<Option<Entries>>,
    covers_from: Sometimes<Option<Date>>,
    covers_to: Sometimes<Option<Date>>,
    #[validate(max_length(2000), url, Storable)]
    source_url: Sometimes<Option<String>>,
    #[validate(max_length(255), Doi, Storable)]
    source_doi: Sometimes<Option<String>>,
}

/// The details of a dataset for everyone who may see it.
pub fn shown(dataset: &Dataset, owner: &User) -> Value {
    json!({
        "id": dataset.id,
        "title": dataset.title,
        "description": dataset.description,
        "licence": dataset.licence,
        "kind": dataset.kind,
        "owner": owner.name,
        "keywords": entries(&dataset.keywords),
        "authors": entries(&dataset.authors),
        "covers_from": dataset.covers_from,
        "covers_to": dataset.covers_to,
        "source_url": dataset.source_url,
        "source_doi": dataset.source_doi,
    })
}

/// A dataset in a list for programs. Its owner has to be loaded.
pub fn listed(dataset: &Dataset) -> Value {
    json!({
        "id": dataset.id,
        "title": dataset.title,
        "licence": dataset.licence,
        "kind": dataset.kind,
        "owner": dataset.owner.name,
    })
}

/// A dataset as a program gets it, for a visitor who may see it.
pub struct Described {
    /// The details, with `withdrawn` and the newest `version`.
    pub shown: Value,
    /// The newest version, unless it is withdrawn and the visitor may not edit the dataset.
    pub version: Option<DatasetVersion>,
    pub may_edit: bool,
}

pub async fn described(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Described> {
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let may_edit = visitor.can(DatasetPolicy::edit, dataset).await?;
    let version = DatasetVersion::newest_shown(dataset.id).await?;
    let withdrawn = version.as_ref().and_then(DatasetVersion::withdrawal);
    // Others learn only that it is withdrawn, as on the page.
    let version = version.filter(|_| withdrawn.is_none() || may_edit);

    let mut shown = shown(dataset, &owner);
    shown["withdrawn"] = withdrawn.into();
    shown["version"] = version.as_ref().map(DatasetVersion::described).into();

    Ok(Described {
        shown,
        version,
        may_edit,
    })
}

/// Stores checked details. The caller has made sure that this person may change the dataset.
pub async fn save(dataset: &mut Dataset, form: Details) -> laravel::Result<()> {
    db::transaction(async |_| {
        // From here on nobody else changes the dataset, and what was not sent stays as it is now. The import holds this
        // lock too, so that no photo gets the old licence afterwards.
        *dataset = Dataset::query()
            .filter(Dataset::id.eq(dataset.id))
            .lock_for_update()
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;

        save_locked(dataset, form).await
    })
    .await
}

async fn save_locked(dataset: &mut Dataset, form: Details) -> laravel::Result<()> {
    // Not a rule on the field: `after_or_equal` also refuses an end date when there is no start.
    let covers_from = form.covers_from.present().copied().unwrap_or(dataset.covers_from);
    let covers_to = form.covers_to.present().copied().unwrap_or(dataset.covers_to);
    if let (Some(from), Some(to)) = (covers_from, covers_to)
        && to < from
    {
        invalid!(covers_to => "The data cannot end before it starts.");
    }

    let is_collection = dataset.kind == DatasetKind::Images;
    if is_collection
        && form
            .licence
            .present()
            .is_some_and(|licence| !collections::is_choice(licence))
    {
        invalid!(licence => "Choose a licence from the list.");
    }
    // What was not sent stays as it is.
    let text = |sent: &Sometimes<Option<Entries>>, now: &str| match sent.present() {
        Some(sent) => sent.clone().unwrap_or_default().0,
        None => now.to_owned(),
    };
    let words = text(&form.keywords, &dataset.keywords);
    let authors = text(&form.authors, &dataset.authors);
    let description = match form.description.present() {
        Some(sent) => sent.clone().unwrap_or_default(),
        None => dataset.description.clone(),
    };
    let source_doi = match form.source_doi.present() {
        Some(sent) => sent.as_deref().map(|typed| doi(typed).into_owned()),
        None => dataset.source_doi.clone(),
    };

    let licence = form.licence.present().unwrap_or(&dataset.licence).clone();
    if is_collection && dataset.licence != licence {
        collections::change_licence(dataset.id, &dataset.licence, &licence).await?;
    }

    update!(dataset {
        title: form.title.present().unwrap_or(&dataset.title).clone(),
        description: description,
        licence: licence,
        keywords: keywords(&words).join("\n"),
        authors: entries(&authors).join("\n"),
        covers_from: covers_from,
        covers_to: covers_to,
        source_url: form.source_url.present().unwrap_or(&dataset.source_url).clone(),
        source_doi: source_doi,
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
