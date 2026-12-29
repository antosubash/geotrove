//! The reasons why a file could not be used are stored in English and translated when someone reads them, so the test of
//! the translations does not see them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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

/// The reasons start like this. One that is put together has its own key, checked below.
const STARTS: [&str; 3] = ["\"This ", "\"Waiting for ", "\"It "];

#[test]
fn every_reason_of_the_converter_and_the_worker_has_a_german_text() -> std::io::Result<()> {
    let german: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(include_str!("../lang/de.json")).expect("lang/de.json is not valid");
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = vec![
        app.join("src/jobs/convert_version.rs"),
        app.join("src/services/covering.rs"),
    ];
    files(&app.join("../services/convert/src"), &mut sources)?;

    let mut missing = Vec::new();
    for path in sources {
        let code = fs::read_to_string(&path)?;
        // Without the tests that stand below the code.
        let code = code.split("#[cfg(test)]").next().unwrap_or_default();
        for start in STARTS {
            for (at, _) in code.match_indices(start) {
                let text = code[at + 1..].split('"').next().unwrap_or_default();
                if !text.contains('{') && !german.contains_key(text) {
                    missing.push(text.to_owned());
                }
            }
        }
    }
    // Put together from the name of the format, and from a number.
    for text in [
        "GeoTIFF",
        "GeoPackage",
        "zip archive",
        "GeoJSON file",
        "CSV file",
        "Parquet file",
        "NetCDF file",
    ]
    .map(|name| format!("This file is damaged or is not a {name}"))
    .into_iter()
    .chain(
        [
            "This archive holds more than :value photos",
            "This file would make :value maps, and at most 1000 can be made. Split it, for example into one file for each year or each variable",
            ":value arrived damaged: its checksum is not the one on Zenodo.",
            ":value is larger than Zenodo says.",
            "The files of this record have changed on Zenodo.",
            "No row of this file has coordinates in degrees. Longitude runs from -180 to 180, latitude from -90 to 90",
            "This file has a value in the column “:value” that does not fit the type of the column",
        ]
        .map(str::to_owned),
    ) {
        if !german.contains_key(&text) {
            missing.push(text);
        }
    }

    missing.sort();
    missing.dedup();
    assert_eq!(missing, Vec::<String>::new());
    Ok(())
}
