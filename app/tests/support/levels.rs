//! The right that each person has in each situation of a dataset.
//!
//! `access-levels.json` lists them. Write it by hand from the tables in `docs/plans/release-1.md` and `release-2.md`,
//! never from what the code answers. A new situation also goes into `arrange`, and a new person into
//! `people` in `support/mod.rs`.

use std::collections::BTreeMap;

use app::models::{AdminOpening, AgreedAccess, Dataset, DatasetVersion, Kind, Project, ProjectAccess, Review, Status};
use app::services::deletions;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Deserialize;

use super::{People, in_days, send_for_review};

const LEVELS: &str = include_str!("../access-levels.json");
const PROJECT_LEVELS: &str = include_str!("../access-projects.json");

/// Each right holds the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Right {
    None,
    /// The details may be read, and nothing else.
    Find,
    See,
    /// Only for assistants: their person decides about each change.
    Propose,
    /// Only for assistants: they may upload a file, which waits until their person releases it.
    Upload,
    Edit,
    Manage,
}

/// The right of each person, by situation.
pub fn levels() -> BTreeMap<String, BTreeMap<String, Right>> {
    serde_json::from_str(LEVELS).expect("access-levels.json gives every person a right")
}

/// The right of each person to a project, by its access. This says nothing about the datasets in it.
pub fn project_levels() -> BTreeMap<String, BTreeMap<String, Right>> {
    serde_json::from_str(PROJECT_LEVELS).expect("access-projects.json gives every person a right")
}

/// The entry of `project_levels` that a situation of the dataset comes with.
pub fn project_in(situation: &str) -> &'static str {
    match opening(situation).or(offer(situation)).and_then(|(_, access)| access) {
        Some(ProjectAccess::Private) => "private project",
        // As `people` makes it.
        Some(ProjectAccess::Shared) | None => "shared project",
        Some(ProjectAccess::Internal) => "internal project",
        Some(ProjectAccess::Public) => "public project",
    }
}

/// The situation in which some who see a version are refused its files.
pub const WITHDRAWN: &str = "version withdrawn";

/// The situation in which only those who may edit learn that the version exists.
pub const UNRELEASED: &str = "newest version not released";

/// The same, but someone reviews the version before its release.
pub const UNRELEASED_IN_REVIEW: &str = "newest version waits for review";

/// The situation in which one administrator has said why they must see the dataset.
pub const OPENED: &str = "opened by an administrator";

/// The situation in which nobody has a right any more.
pub const DELETED: &str = "dataset deleted";

/// Brings the dataset and its version into a situation from `access-levels.json`.
pub async fn arrange(situation: &str, people: &People) -> laravel::Result<()> {
    let dataset = &people.dataset;
    if let Some((agreed, access)) = opening(situation) {
        return open(people, agreed, access).await;
    }
    if let Some((agreed, access)) = offer(situation) {
        open(people, agreed, access).await?;
        return offer_to_find(dataset).await;
    }
    match situation {
        "public from tomorrow, no project" => open_from(people, in_days(1), None).await?,
        "public since yesterday, no project" => open_from(people, in_days(-1), None).await?,
        "public since yesterday, shared project" => {
            open_from(people, in_days(-1), Some(ProjectAccess::Shared)).await?;
        }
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
            hold_version(dataset).await?;
        }
        "waits for review" => {
            send_for_review(dataset, &people.reviewers, None).await?;
        }
        UNRELEASED_IN_REVIEW => {
            let version = hold_version(dataset).await?;
            send_for_review(dataset, &people.reviewers, version.as_ref()).await?;
        }
        // Longer than the app gives, because the matrix lets minutes pass between two people.
        OPENED => open_as_administrator(people, 24).await?,
        "opening by an administrator over" => open_as_administrator(people, -1).await?,
        DELETED => deletions::delete(dataset).await?,
        other => panic!("say in `arrange` in app/tests/support/levels.rs how a dataset gets into: {other}"),
    }

    Ok(())
}

/// Whether this person sees the dataset in the browser only, and not with a token of a script: an administrator who has
/// opened it, and someone who reviews it.
pub fn only_in_browser(who: &str, situation: &str) -> bool {
    let is_for_review = match who {
        "reviewer" => situation.ends_with("waits for review") || situation.ends_with("someone reviews it"),
        // In the group too, and nothing is shared with them there.
        "editor" => situation == "open to assistants, someone reviews it",
        _ => false,
    };

    who == "administrator" && situation.ends_with(OPENED) || is_for_review
}

/// Takes back the release of the version, if there is one. An archive of photos never waits.
async fn hold_version(dataset: &Dataset) -> laravel::Result<Option<DatasetVersion>> {
    let waits = DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::kind.ne(Kind::Images);
    let versions = DatasetVersion::query().filter(waits);
    update!(versions.clone() { released_at: None }).await?;

    versions.first().await
}

/// Gives the administrator, and not the other one, an opening that ends in so many hours.
pub async fn open_as_administrator(people: &People, hours: i64) -> laravel::Result<()> {
    create!(AdminOpening {
        user_id: people.named("administrator").id,
        dataset_id: people.dataset.id,
        reason: "To test it",
        expires_at: laravel::now().plus(hours.hours()),
    })
    .await?;

    Ok(())
}

/// Lets everyone find the dataset, as far as its project allows.
pub async fn offer_to_find(dataset: &Dataset) -> laravel::Result<()> {
    let mut dataset = Dataset::find_or_fail(dataset.id).await?;

    update!(dataset { on_request: true }).await
}

/// Closes every dataset there is, so that a public one of an earlier situation does not turn up in the next.
pub async fn hold_all_back() -> laravel::Result<()> {
    // Only those that need it: storing every row again for each situation makes the tests ever slower.
    let is_open =
        Dataset::agreed_access.is_not_null() | Dataset::public_from.is_not_null() | Dataset::on_request.eq(true);
    update!(Dataset::query().filter(is_open) {
        agreed_access: None::<AgreedAccess>,
        public_from: None::<Timestamp>,
        on_request: false,
    })
    .await?;
    AdminOpening::query().delete().await?;
    Review::query().filter(Review::waiting()).delete().await?;

    Ok(())
}

/// What the owner agreed to, and what the project of the dataset allows, if it is in one.
fn opening(situation: &str) -> Option<(Option<AgreedAccess>, Option<ProjectAccess>)> {
    let (agreed, project) = situation.strip_prefix("agreed to ")?.split_once(", ")?;
    let agreed = match agreed {
        "nothing" => None,
        "members" => Some(AgreedAccess::Shared),
        "internal" => Some(AgreedAccess::Internal),
        "public" => Some(AgreedAccess::Public),
        _ => return None,
    };
    let access = match project {
        "no project" => None,
        "private project" => Some(ProjectAccess::Private),
        "shared project" => Some(ProjectAccess::Shared),
        "internal project" => Some(ProjectAccess::Internal),
        "public project" => Some(ProjectAccess::Public),
        _ => return None,
    };

    Some((agreed, access))
}

/// The same for a dataset that everyone may find.
fn offer(situation: &str) -> Option<(Option<AgreedAccess>, Option<ProjectAccess>)> {
    match situation {
        "on request, no project" => Some((None, None)),
        "on request and open to staff, no project" => Some((Some(AgreedAccess::Internal), None)),
        "on request, shared project" => Some((None, Some(ProjectAccess::Shared))),
        "on request, public project" => Some((None, Some(ProjectAccess::Public))),
        _ => None,
    }
}

/// Puts the dataset into the project of `people`, if there is an access to give that, and agrees to a level.
pub async fn open(people: &People, agreed: Option<AgreedAccess>, access: Option<ProjectAccess>) -> laravel::Result<()> {
    // As they are now, because Laravel only stores what differs from what was loaded.
    let mut dataset = Dataset::find_or_fail(people.dataset.id).await?;
    let mut project = Project::find_or_fail(people.project.id).await?;
    if let Some(access) = access {
        update!(project { access: access }).await?;
    }
    update!(dataset {
        project_id: access.map(|_| project.id),
        agreed_access: agreed,
        public_from: None::<Timestamp>,
    })
    .await?;

    Ok(())
}

/// The same, with nothing agreed but that the dataset is public from a moment on.
pub async fn open_from(
    people: &People,
    public_from: Option<Timestamp>,
    access: Option<ProjectAccess>,
) -> laravel::Result<()> {
    open(people, None, access).await?;
    let mut dataset = Dataset::find_or_fail(people.dataset.id).await?;

    update!(dataset {
        public_from: public_from
    })
    .await
}
