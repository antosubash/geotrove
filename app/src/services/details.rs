//! How the details that people type are cleaned before they are checked and stored.

use std::collections::HashSet;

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
pub fn doi(typed: &str) -> &str {
    ["https://doi.org/", "http://doi.org/", "https://dx.doi.org/", "doi:"]
        .iter()
        .find_map(|prefix| typed.strip_prefix(prefix))
        .unwrap_or(typed)
        .trim()
}
