//! What a chat or a social network shows for a link. Only for what guests can read on the page too, whoever asks: a page
//! that someone saves or forwards tells nothing.

use laravel::head::{self, Head};
use laravel::prelude::*;

/// Puts the title and the description into the head of the page.
pub fn name(title: &str, description: &str) {
    let mut page = Head::new().title(title);
    let description = description.squish();
    if !description.is_empty() {
        page = page.description(description.limit(200));
    }
    head::merge(page);
}

/// The words of a Markdown text, without the marks of headings, lists, emphasis and links.
pub fn plain(markdown: &str) -> String {
    let lines = markdown.lines().map(|line| {
        let line = line.trim_start().trim_start_matches(['#', '>']).trim_start();
        let numbered = line.trim_start_matches(|letter: char| letter.is_ascii_digit());
        let line = numbered.strip_prefix(". ").filter(|_| numbered != line).unwrap_or(line);
        line.trim_start_matches("- ").trim_start_matches("* ")
    });
    // Not `_`, which stands in the names of files and columns too.
    let mut text = lines.collect::<Vec<_>>().join(" ").replace(['*', '`'], "");
    // A link keeps its words and loses its address.
    while let Some(middle) = text.find("](") {
        let Some(end) = text[middle..].find(')').map(|end| middle + end) else {
            break;
        };
        text.replace_range(middle..=end, "");
        if let Some(open) = text[..middle].rfind('[') {
            text.remove(open);
        }
    }

    text
}
