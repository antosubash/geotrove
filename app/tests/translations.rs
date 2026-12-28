//! Finds texts of the server that nobody can translate, or that `lang/` does not translate yet. The same for the pages
//! is in `resources/js/lib/translations.test.ts`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Files that are not translated yet. A new file never goes here.
const WAITING: &[&str] = &[
    "resources/views/mail/address-change-email.html",
    "resources/views/mail/confirm-new-address-email.html",
    "resources/views/mail/contact-email.html",
    "resources/views/mail/dataset-moved-email.html",
    "resources/views/mail/dataset-opened-email.html",
    "resources/views/mail/dataset-received-email.html",
    "resources/views/mail/dataset-shared-email.html",
    "resources/views/mail/file-failed-email.html",
    "resources/views/mail/file-ready-email.html",
    "resources/views/mail/held-back-email.html",
    "resources/views/mail/invitation-email.html",
    "resources/views/mail/originals-end-email.html",
    "resources/views/mail/turn-off.html",
    "resources/views/mail/warning-email.html",
    "src/http/handlers/account.rs",
    "src/http/handlers/admin/accounts.rs",
    "src/http/handlers/admin/datasets.rs",
    "src/http/handlers/admin/groups.rs",
    "src/http/handlers/admin/settings.rs",
    "src/http/handlers/assistants.rs",
    "src/http/handlers/auth/password_reset_links.rs",
    "src/http/handlers/auth/password_resets.rs",
    "src/http/handlers/auth/registrations.rs",
    "src/http/handlers/auth/verifications.rs",
    "src/http/handlers/checks.rs",
    "src/http/handlers/datasets.rs",
    "src/http/handlers/grants.rs",
    "src/http/handlers/images.rs",
    "src/http/handlers/imports.rs",
    "src/http/handlers/invitations.rs",
    "src/http/handlers/projects.rs",
    "src/http/handlers/proposals.rs",
    "src/http/handlers/styles.rs",
    "src/http/handlers/tiles.rs",
    "src/http/handlers/tokens.rs",
    "src/http/handlers/two_step.rs",
    "src/http/handlers/uploads.rs",
    "src/mail.rs",
    "src/policies/dataset.rs",
    "src/services/checking.rs",
    "src/services/contact.rs",
    "src/services/deletions.rs",
    "src/services/details.rs",
    "src/services/groups.rs",
    "src/services/invitations.rs",
    "src/services/openness.rs",
    "src/services/owners.rs",
    "src/services/proposals.rs",
    "src/services/questions.rs",
    "src/services/styles.rs",
    "src/services/uploads.rs",
    "src/validation.rs",
];

/// Calls whose first text is a key of `lang/`, by hand or by Laravel.
const KEYS: &[&str] = &["lang::get!(", ".message(", ".reject(", "label = ", "subject = ", "__("];

/// Places where a text goes to a person as it is written.
const WRITTEN: &[&str] = &[
    "=> ",
    "with(\"status\", ",
    "abort(404, ",
    "abort(403, ",
    "abort(409, ",
    "abort_with(403, ",
    "abort_with(409, ",
    "abort_with(422, ",
];

/// The text in quotes that `code` starts with, as the program reads it.
fn literal(code: &str) -> Option<String> {
    let mut letters = code.trim_start().strip_prefix('"')?.chars();
    let mut text = String::new();
    loop {
        match letters.next()? {
            '"' => return Some(text),
            '\\' => match letters.next()? {
                // A line that goes on: the spaces before the next words do not count.
                '\n' => {
                    let rest = letters.as_str().trim_start();
                    letters = rest.chars();
                }
                'n' => text.push('\n'),
                other => text.push(other),
            },
            letter => text.push(letter),
        }
    }
}

/// The texts that follow one of `markers`.
fn after<'a>(code: &'a str, markers: &'a [&str]) -> impl Iterator<Item = String> + 'a {
    markers
        .iter()
        .flat_map(move |marker| code.match_indices(marker).map(|(at, _)| &code[at + marker.len()..]))
        .filter_map(literal)
}

/// What a mail template says outside `__()`.
fn words_of(template: &str) -> String {
    let mut words = String::new();
    // Scripts say nothing to a reader, and `&copy;` and its like are signs.
    let mut rest = template;
    while let Some(start) = rest.find(['<', '{']) {
        words.push_str(&rest[..start]);
        let tail = &rest[start..];
        let end = match tail.get(..2) {
            Some("{{") => "}}",
            Some("{%") => "%}",
            Some("{#") => "#}",
            _ if tail.starts_with("<script") => "</script>",
            _ if tail.starts_with('<') => ">",
            _ => "{",
        };
        rest = tail.find(end).map_or("", |at| &tail[at + end.len()..]);
    }
    words.push_str(rest);

    words
        .split_whitespace()
        .filter(|word| !(word.starts_with('&') && word.ends_with(';')))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether an email is sent without saying in which language.
fn emails_in_no_language(code: &str) -> usize {
    code.match_indices("mail::to(")
        .filter(|(at, _)| {
            let statement = code[*at..].split(';').next().unwrap_or_default();
            !statement.contains(".locale(")
        })
        .count()
}

/// The names of the fields that a form checks, as a message writes them.
fn fields_of(code: &str) -> Vec<String> {
    let mut fields = Vec::new();
    for input in code.split("#[laravel::input]").skip(1) {
        let body = input.split("\n}").next().unwrap_or_default();
        let mut label_given = false;
        for line in body.lines().map(str::trim) {
            label_given |= line.contains("label = ");
            if !body.contains("#[validate(") || line.starts_with(['#', '/']) || line.contains("struct ") {
                continue;
            }
            if let Some((name, _)) = line.split_once(": ") {
                let name = name.trim_start_matches("pub ");
                if !label_given && name.chars().all(|letter| letter.is_ascii_lowercase() || letter == '_') {
                    fields.push(name.replace('_', " "));
                }
                label_given = false;
            }
        }
    }

    fields
}

#[test]
fn every_field_that_a_message_can_name_is_translated() -> std::io::Result<()> {
    let german = german();
    let mut all = Vec::new();
    files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all)?;
    // Only the API and the assistants send those, in English.
    all.retain(|path| !path.to_string_lossy().contains("/api/") && !path.to_string_lossy().contains("/mcp/"));

    let mut missing = BTreeSet::new();
    for path in all {
        missing.extend(
            fields_of(&fs::read_to_string(path)?)
                .into_iter()
                .filter(|field| !german.contains_key(field)),
        );
    }

    assert_eq!(missing, BTreeSet::new());
    Ok(())
}

fn has_words(text: &str) -> bool {
    text.split(|letter: char| !letter.is_alphabetic())
        .any(|word| word.len() > 1)
}

fn problems(path: &Path, code: &str, german: &BTreeMap<String, serde_json::Value>) -> Vec<String> {
    let mut found = Vec::new();
    let mut keys: Vec<String> = after(code, KEYS).collect();
    // The plural is the key of `choice!`: the second text after the count.
    for marker in ["lang::choice!(", "trans_choice("] {
        for (at, _) in code.match_indices(marker) {
            let arguments = &code[at + marker.len()..];
            let plural = arguments
                .split_once(',')
                .and_then(|(_, rest)| rest.split_once(','))
                .and_then(|(_, rest)| literal(rest));
            keys.extend(plural);
        }
    }
    keys.retain(|key| !german.contains_key(key));
    found.extend(keys.into_iter().map(|key| format!("no German text: {key}")));

    if path.extension().is_some_and(|extension| extension == "html") {
        let words = words_of(code);
        if has_words(&words) {
            found.push(format!("not translatable: {words}"));
        }
    } else {
        // Only in what the macro holds, because `=>` also leads a `match` arm.
        let invalid = code
            .match_indices("invalid!(")
            .filter_map(|(at, _)| code[at..].split(");").next());
        let written = invalid
            .flat_map(|held| after(held, &WRITTEN[..1]).collect::<Vec<_>>())
            .chain(after(code, &WRITTEN[1..]));
        found.extend(written.map(|text| format!("not translatable: {text}")));
    }

    found
}

fn files(folder: &Path, into: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, into)?;
        } else {
            into.push(path);
        }
    }

    Ok(())
}

fn german() -> BTreeMap<String, serde_json::Value> {
    serde_json::from_str(include_str!("../lang/de.json")).expect("lang/de.json is not valid")
}

#[test]
fn every_text_of_the_server_is_translated_apart_from_the_files_that_wait() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let german = german();
    let mut all = Vec::new();
    files(&root.join("src"), &mut all)?;
    // Assistants read what the MCP server says, so it stays in English.
    all.retain(|path| !path.starts_with(root.join("src/mcp")));
    files(&root.join("resources/views"), &mut all)?;
    all.sort();

    let mut wrong = Vec::new();
    let mut waiting = BTreeSet::new();
    for path in all {
        let name = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let code = fs::read_to_string(&path)?;
        // Also in a file that waits: the language of an email does not wait for its words. The command that tries the
        // mail server has no reader.
        if name != "src/console/settings.rs" && emails_in_no_language(&code) > 0 {
            wrong.push(format!("{name}: an email has no language, see `language::of_reader`"));
        }
        let found = problems(&path, &code, &german);
        if found.is_empty() {
            continue;
        }
        if WAITING.contains(&name.as_str()) {
            waiting.insert(name);
        } else {
            wrong.extend(found.into_iter().map(|problem| format!("{name}: {problem}")));
        }
    }
    // A file that is done comes off the list, so that it stays done.
    wrong.extend(
        WAITING
            .iter()
            .filter(|name| !waiting.contains(**name))
            .map(|name| format!("{name}: take it off the list of waiting files")),
    );

    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    Ok(())
}

#[test]
fn a_new_text_that_is_not_translated_is_noticed() {
    let code = r#"invalid!(name => "Too long."); lang::get!("Nowhere in the file"); .with("status", "Saved.");"#;

    assert_eq!(
        problems(Path::new("new.rs"), code, &german()),
        [
            "no German text: Nowhere in the file",
            "not translatable: Too long.",
            "not translatable: Saved."
        ]
    );
    assert_eq!(
        problems(Path::new("new.html"), "<p class=\"x\">Hello {{ name }}</p>", &german()),
        ["not translatable: Hello"]
    );
}

#[test]
fn every_translation_is_filled_in() {
    let empty: Vec<String> = german()
        .into_iter()
        .filter(|(_, translation)| match translation {
            serde_json::Value::String(text) => text.is_empty(),
            forms => forms.as_object().is_none_or(|forms| {
                !forms.contains_key("other") || forms.values().any(|form| form.as_str() == Some(""))
            }),
        })
        .map(|(key, _)| key)
        .collect();

    assert_eq!(empty, Vec::<String>::new());
}
