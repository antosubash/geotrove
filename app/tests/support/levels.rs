//! The right that each person has in each situation of a dataset.
//!
//! `access-levels.json` lists them. Write it by hand from the tables in `docs/plans/release-1.md`,
//! never from what the code answers. A new situation also goes into `arrange`, and a new person into
//! `people` in `support/mod.rs`.

use std::collections::BTreeMap;

use app::models::{Dataset, DatasetVersion, Status};
use app::services::deletions;
use laravel::model::update;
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

/// The situation in which some who see a version are refused its files.
pub const WITHDRAWN: &str = "version withdrawn";

/// The situation in which only those who may edit learn that the version exists.
pub const UNRELEASED: &str = "newest version not released";

/// The situation in which nobody has a right any more.
pub const DELETED: &str = "dataset deleted";

/// Brings the dataset and its version into a situation from `access-levels.json`.
pub async fn arrange(situation: &str, dataset: &Dataset) -> laravel::Result<()> {
    match situation {
        // As it starts: private to its owner and the people it is shared with.
        "held back" => {}
        // An upload that is not finished cannot be withdrawn.
        WITHDRAWN => {
            let ready = DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::status.eq(Status::Ready);
            for mut version in DatasetVersion::query().filter(ready).get().await? {
                update!(version {
                    withdrawn_at: laravel::now()
                })
                .await?;
            }
        }
        UNRELEASED => {
            let versions = DatasetVersion::query().filter(DatasetVersion::dataset_id.eq(dataset.id));
            update!(versions { released_at: None }).await?;
        }
        DELETED => deletions::delete(dataset).await?,
        other => panic!("say in `arrange` in app/tests/support/levels.rs how a dataset gets into: {other}"),
    }

    Ok(())
}
