use laravel::lang;

/// A number of bytes as people read it, such as "1.2 MB".
pub fn readable_size(bytes: u64) -> String {
    let (unit, name) = match bytes {
        1_000_000_000.. => (1_000_000_000, "GB"),
        1_000_000.. => (1_000_000, "MB"),
        1_000.. => (1_000, "KB"),
        1 => return lang::get!("1 byte"),
        _ => return lang::get!(":count bytes", count = bytes),
    };

    // Rounded down to one digit after the point.
    match (bytes / unit, bytes % unit / (unit / 10)) {
        (whole, 0) => format!("{whole} {name}"),
        (whole, tenths) => format!("{whole}{}{tenths} {name}", decimal_point()),
    }
}

fn decimal_point() -> char {
    // A language that writes another sign comes with its line here.
    if lang::locale() == "de" { ',' } else { '.' }
}
