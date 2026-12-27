use laravel::validation::{Field, RuleError, ValidationRule};

use crate::services::details::{doi, entries, keywords};

/// Text that PostgreSQL can store. It refuses the NUL character, which would end in an error page.
pub struct Storable;

impl ValidationRule for Storable {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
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
        let Some(text) = field.value.and_then(|value| value.as_str()) else {
            return Ok(());
        };
        let lines = (self.split)(text);

        if lines.len() > self.count {
            Err(field.reject(format!("Enter at most {} :attribute, one per line.", self.count)))
        } else if lines.iter().any(|line| line.chars().count() > self.length) {
            Err(field.reject(format!(
                "Each line of :attribute may have at most {} characters.",
                self.length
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
