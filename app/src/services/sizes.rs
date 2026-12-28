/// A number of bytes as people read it, such as "1.2 MB".
pub fn readable_size(bytes: u64) -> String {
    let (unit, name) = match bytes {
        1_000_000_000.. => (1_000_000_000, "GB"),
        1_000_000.. => (1_000_000, "MB"),
        1_000.. => (1_000, "KB"),
        1 => return "1 byte".to_owned(),
        _ => return format!("{bytes} bytes"),
    };

    // Rounded down to one digit after the point.
    match (bytes / unit, bytes % unit / (unit / 10)) {
        (whole, 0) => format!("{whole} {name}"),
        (whole, tenths) => format!("{whole}.{tenths} {name}"),
    }
}
