//! Titles, names and messages come from other people. Printed as they are, they could move the
//! cursor, rename the window or turn a line around.

use std::fmt::Arguments;
use std::io::{ErrorKind, Write, stdout};

use serde_json::Value;

/// `println!` that does not panic when nobody reads any more, as with `geotrove list | head`.
macro_rules! say {
    ($($line:tt)*) => {
        crate::text::line(format_args!($($line)*))
    };
}
pub(crate) use say;

/// Writes a line of results. The command goes on if the pipe is closed; any other failure ends it.
pub fn line(text: Arguments) {
    if let Err(error) = writeln!(stdout(), "{text}")
        && error.kind() != ErrorKind::BrokenPipe
    {
        eprintln!("geotrove: cannot write the result: {error}");
        std::process::exit(1);
    }
}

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
    // The others, and `:`, mean something to Windows.
    let safe: String = last
        .chars()
        .map(|c| if steers(c) || ":<>\"|?*".contains(c) { '_' } else { c })
        .collect();
    let safe = safe.trim_start_matches('.').trim_end_matches(['.', ' ']);
    if safe.is_empty() {
        return None;
    }
    let device = safe.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let is_device = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (device.len() == 4
            && (device.starts_with("COM") || device.starts_with("LPT"))
            && device.ends_with(|c: char| c.is_ascii_digit()));
    let safe = if is_device { format!("_{safe}") } else { safe.to_owned() };

    Some(shortened(&safe, 200))
}

/// At most `limit` bytes of a name, keeping its ending.
pub fn shortened(name: &str, limit: usize) -> String {
    if name.len() <= limit {
        return name.to_owned();
    }
    let ending = name
        .rfind('.')
        .map(|at| &name[at..])
        .filter(|ending| ending.len() <= 16)
        .unwrap_or_default();
    let mut end = limit - ending.len();
    while !name.is_char_boundary(end) {
        end -= 1;
    }

    format!("{}{ending}", &name[..end])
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
            ("CON.tif", Some("_CON.tif")),
            ("com1", Some("_com1")),
            ("a<b>?.tif", Some("a_b__.tif")),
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
