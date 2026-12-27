//! Titles, names and messages come from other people. Printed as they are, they could move the
//! cursor, rename the window or turn a line around.

use serde_json::Value;

/// Text to print on one line.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' | '\t' => ' ',
            c if steers(c) => '\u{fffd}',
            c => c,
        })
        .collect()
}

/// Text that may have several lines.
pub fn clean_lines(text: &str) -> String {
    text.split('\n').map(clean).collect::<Vec<_>>().join("\n")
}

/// The same value, with what JSON leaves raw written as escapes, so that it reads back unchanged.
pub fn json(value: &Value) -> String {
    format!("{value:#}")
        .chars()
        .map(|c| match c {
            '\n' => c.to_string(),
            c if steers(c) => format!("\\u{:04x}", u32::from(c)),
            c => c.to_string(),
        })
        .collect()
}

/// Control characters, and those that change the direction of the text.
fn steers(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A name for a new file from the name that the server gives: never a path, never a hidden file.
pub fn file_name(name: &str) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    // `:` names a drive or a stream on Windows.
    let safe: String = last
        .chars()
        .map(|c| if steers(c) || c == ':' { '_' } else { c })
        .collect();
    let safe = safe.trim_start_matches('.').trim_end_matches(['.', ' ']);

    (!safe.is_empty()).then(|| safe.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_the_server_stays_in_the_folder() {
        for (from, to) in [
            ("snow.tif", Some("snow.tif")),
            ("../../.profile", Some("profile")),
            ("/etc/passwd", Some("passwd")),
            (r"..\..\evil.tif", Some("evil.tif")),
            ("C:evil.tif", Some("C_evil.tif")),
            ("a\u{1b}b.tif", Some("a_b.tif")),
            ("..", None),
            ("data/", None),
        ] {
            assert_eq!(file_name(from).as_deref(), to, "{from:?}");
        }
    }

    #[test]
    fn json_keeps_the_value_without_raw_controls() {
        let value = Value::from("a\u{7f}\u{9b}\u{202e}\nb");
        let printed = json(&value);

        assert!(!printed.chars().any(steers), "{printed:?}");
        assert_eq!(serde_json::from_str::<Value>(&printed).unwrap(), value);
    }
}
