//! The right that each person's AI assistant has in each situation of a dataset.
//!
//! `access-assistants.json` lists them. Write it by hand from the rules in `docs/plans/ai-access.md`,
//! never from what the code answers. A new situation also goes into `arrange_for_assistants`.

use std::collections::BTreeMap;

use app::models::{AgreedAccess, Dataset, Grant, GrantRole, Invitation, ProjectAccess, User};
use app::services::tokens::{self, Holder};
use laravel::auth::NewAccessToken;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

use super::levels::{Right, offer_to_find, open, open_as_administrator, open_from};
use super::{People, in_days, send_for_review};

const LEVELS: &str = include_str!("../access-assistants.json");

/// The right of each person's assistant, by situation. A guest has no token, so no assistant either.
pub fn assistant_levels() -> BTreeMap<String, BTreeMap<String, Right>> {
    serde_json::from_str(LEVELS).expect("access-assistants.json gives every person a right")
}

/// Brings the dataset into a situation from `access-assistants.json`.
pub async fn arrange_for_assistants(situation: &str, people: &People) -> laravel::Result<()> {
    let (to_assistants, shared, invited) = match situation {
        "held back" => (false, true, None),
        "held back, shared with nobody" => (false, false, None),
        "open to assistants" => (true, true, None),
        "open to assistants, shared with nobody" => (true, false, None),
        "open to assistants, someone is invited" => (true, false, Some(GrantRole::Viewer)),
        "open to assistants, an editor is invited" => (true, false, Some(GrantRole::Editor)),
        "open to assistants, private project may open it later" => {
            open(people, Some(AgreedAccess::Shared), Some(ProjectAccess::Private)).await?;
            (true, false, None)
        }
        "open to assistants, project members see it" => {
            open(people, Some(AgreedAccess::Shared), Some(ProjectAccess::Shared)).await?;
            (true, false, None)
        }
        "open to assistants, opened by an administrator" => {
            open_as_administrator(people, 24).await?;
            (true, false, None)
        }
        "project members see it" => {
            open(people, Some(AgreedAccess::Shared), Some(ProjectAccess::Shared)).await?;
            (false, false, None)
        }
        "open to assistants, staff see it" => {
            open(people, Some(AgreedAccess::Internal), None).await?;
            (true, false, None)
        }
        "staff see it" => {
            open(people, Some(AgreedAccess::Internal), None).await?;
            (false, false, None)
        }
        "open to assistants, public from tomorrow" => {
            open_from(people, in_days(1), None).await?;
            (true, false, None)
        }
        "public from tomorrow" => {
            open_from(people, in_days(1), None).await?;
            (false, false, None)
        }
        "public since yesterday" => {
            open_from(people, in_days(-1), None).await?;
            (false, false, None)
        }
        "public since yesterday, but only project members see it" => {
            open_from(people, in_days(-1), Some(ProjectAccess::Shared)).await?;
            (false, false, None)
        }
        "public, but only project members see it" => {
            open(people, Some(AgreedAccess::Public), Some(ProjectAccess::Shared)).await?;
            (false, false, None)
        }
        "everyone may find it" => {
            offer_to_find(&people.dataset).await?;
            (false, false, None)
        }
        "open to assistants, everyone may find it" => {
            offer_to_find(&people.dataset).await?;
            (true, false, None)
        }
        "open to assistants, someone reviews it" => {
            send_for_review(&people.dataset, &people.reviewers, None).await?;
            (true, false, None)
        }
        "public" => {
            open(people, Some(AgreedAccess::Public), None).await?;
            (false, false, None)
        }
        other => panic!("say in `arrange_for_assistants` how a dataset gets into: {other}"),
    };

    let mut dataset = Dataset::find_or_fail(people.dataset.id).await?;
    update!(dataset {
        open_to_assistants: to_assistants
    })
    .await?;
    if !shared {
        // The grant that is over stays: it opens nothing.
        Grant::query()
            .filter(
                Grant::dataset_id.eq(dataset.id)
                    & (Grant::group_id.is_not_null()
                        | Grant::user_id.is_not_in([
                            people.named("colleague with an expired grant").id,
                            people.named("expired editor").id,
                        ])),
            )
            .delete()
            .await?;
    }
    Invitation::query()
        .filter(Invitation::dataset_id.eq(dataset.id))
        .delete()
        .await?;
    invite(&dataset, "too-late@example.org", GrantRole::Editor, -1).await?;
    if let Some(role) = invited {
        invite(&dataset, "invited@example.org", role, 1).await?;
    }

    Ok(())
}

async fn invite(dataset: &Dataset, email: &str, role: GrantRole, days: i64) -> laravel::Result<()> {
    create!(Invitation {
        dataset_id: dataset.id,
        email: email,
        role: role,
        token_hash: laravel::str::uuid7().to_string(),
        expires_at: laravel::now().plus(days.days()),
    })
    .await?;

    Ok(())
}

/// A token with every right that this kind can have.
pub async fn token(user: &User, holder: Holder) -> laravel::Result<NewAccessToken> {
    tokens::issue(user, "Test", holder, true, 30).await
}
