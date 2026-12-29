//! Why a file could not be used, in the language of the reader. The reason is stored in English: the converter and the
//! worker write it without a reader, and the API gives it as it is.

use laravel::lang;

/// Reasons with a name or a number in them: what stands before it, what stands after it, and the key in `lang/`.
const WITH_A_VALUE: [(&str, &str, &str); 5] = [
    (
        "This file has a value in the column “",
        "” that does not fit the type of the column",
        "This file has a value in the column “:value” that does not fit the type of the column",
    ),
    (
        "This archive holds more than ",
        " photos",
        "This archive holds more than :value photos",
    ),
    (
        "This file would make ",
        " maps, and at most 1000 can be made. Split it, for example into one file for each year or each variable",
        "This file would make :value maps, and at most 1000 can be made. Split it, for example into one file for each year or each variable",
    ),
    (
        "",
        " arrived damaged: its checksum is not the one on Zenodo.",
        ":value arrived damaged: its checksum is not the one on Zenodo.",
    ),
    ("", " is larger than Zenodo says.", ":value is larger than Zenodo says."),
];

/// A reason that is not known reads as it was written.
pub fn in_readers_language(reason: &str) -> String {
    // The reason why a photo could not be covered holds another one.
    if let Some(inner) = reason
        .strip_prefix("Faces and number plates could not be covered. ")
        .and_then(|rest| rest.strip_suffix('.'))
    {
        return lang::get!(
            "Faces and number plates could not be covered. :reason.",
            reason = in_readers_language(inner)
        );
    }
    let whole = lang::get!(reason);
    if whole != reason {
        return whole;
    }

    WITH_A_VALUE
        .iter()
        .find_map(|(before, after, key)| {
            let value = reason.strip_prefix(before)?.strip_suffix(after)?;
            Some(lang::get!(*key, value = value))
        })
        .unwrap_or(whole)
}
