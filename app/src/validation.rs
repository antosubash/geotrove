use std::borrow::Cow;

use laravel::lang;
use laravel::validation::{Field, InvalidInput, RuleError, ValidationRule};

use crate::services::details::{doi, entries, keywords};

/// The text of a field. Rules see what was sent and not what it is decoded to, so a list is joined
/// here just as `Entries` does it.
fn text<'a>(field: &'a Field<'_>) -> Option<Cow<'a, str>> {
    let value = field.value?;
    if let Some(text) = value.as_str() {
        return Some(text.into());
    }
    let list: Vec<_> = value.as_array()?.iter().filter_map(|entry| entry.as_str()).collect();

    Some(list.join("\n").into())
}

/// Everything that is wrong with a form, for whoever has no form to show it on. All at once, so that one more try is
/// enough.
pub fn reasons(invalid: &InvalidInput) -> String {
    let messages: Vec<_> = invalid.errors().values().flatten().map(ToString::to_string).collect();

    messages.join(" ")
}

/// Text that PostgreSQL can store. It refuses the NUL character, which would end in an error page.
pub struct Storable;

impl ValidationRule for Storable {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match text(field) {
            Some(text) if text.contains('\0') => {
                Err(field.reject("The :attribute field contains a character that cannot be stored."))
            }
            _ => Ok(()),
        }
    }
}

/// A list typed one per line, counted as it will be stored.
pub struct Lines {
    split: fn(&str) -> Vec<&str>,
    pub count: usize,
    pub length: usize,
}

impl Lines {
    pub fn keywords() -> Self {
        Self {
            split: keywords,
            count: 20,
            length: 100,
        }
    }

    pub fn authors() -> Self {
        Self {
            split: entries,
            count: 50,
            length: 255,
        }
    }
}

impl ValidationRule for Lines {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let Some(text) = text(field) else {
            return Ok(());
        };
        let lines = (self.split)(&text);

        if lines.len() > self.count {
            Err(field.reject(lang::get!(
                "Enter at most :max :attribute, one per line.",
                max = self.count
            )))
        } else if lines.iter().any(|line| line.chars().count() > self.length) {
            Err(field.reject(lang::get!(
                "Each line of :attribute may have at most :max characters.",
                max = self.length
            )))
        } else {
            Ok(())
        }
    }
}

/// A DOI, alone or as the address that leads to it.
pub struct Doi;

impl ValidationRule for Doi {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let Some(text) = field.value.and_then(|value| value.as_str()) else {
            return Ok(());
        };
        let doi = doi(text);

        // Every DOI is "10.", the registrant, a slash and a name.
        let complete = doi.strip_prefix("10.").and_then(|rest| rest.split_once('/'));
        if complete.is_some_and(|(registrant, name)| !registrant.is_empty() && !name.is_empty())
            && !doi.contains(|c: char| c.is_whitespace() || c.is_control() || c == char::REPLACEMENT_CHARACTER)
        {
            Ok(())
        } else {
            Err(field.reject("Enter a DOI, such as 10.5281/zenodo.123."))
        }
    }
}
