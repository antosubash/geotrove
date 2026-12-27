//! The right that each person has in each situation of a dataset.
//!
//! `access-levels.json` lists them. Write it by hand from the tables in `docs/plans/release-1.md`,
//! never from what the code answers. A new situation also goes into `arrange`, and a new person into
//! `people` in `support/mod.rs`.

use std::collections::BTreeMap;

use serde::Deserialize;

const LEVELS: &str = include_str!("../access-levels.json");

/// Each right holds the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Right {
    None,
    See,
    Edit,
    Manage,
}

/// The right of each person, by situation.
pub fn levels() -> BTreeMap<String, BTreeMap<String, Right>> {
    serde_json::from_str(LEVELS).expect("access-levels.json gives every person a right")
}

/// Brings the dataset into a situation from `access-levels.json`.
pub fn arrange(situation: &str) {
    match situation {
        // As it starts: private to its owner and the people it is shared with.
        "held back" => {}
        other => panic!("say in `arrange` in app/tests/support/levels.rs how a dataset gets into: {other}"),
    }
}
