//! The right that each person's AI assistant has in each situation of a dataset.
//!
//! `access-assistants.json` lists them. Write it by hand from the rules in `docs/plans/ai-access.md`,
//! never from what the code answers. A new situation also goes into `arrange_for_assistants`.

use std::collections::BTreeMap;

use app::models::{AgreedAccess, Dataset, Grant, Invitation, ProjectAccess, User};
use app::services::tokens::{self, Holder};
use laravel::auth::NewAccessToken;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

use super::levels::{Right, open, open_from};
use super::{People, in_days};

const LEVELS: &str = include_str!("../access-assistants.json");

/// The right of each person's assistant, by situation. A guest has no token, so no assistant either.
pub fn assistant_levels() -> BTreeMap<String, BTreeMap<String, Right>> {
    serde_json::from_str(LEVELS).expect("access-assistants.json gives every person a right")
}

/// Brings the dataset into a situation from `access-assistants.json`.
pub async fn arrange_for_assistants(situation: &str, people: &People) -> laravel::Result<()> {
    let mut dataset = people.dataset.clone();
    let (to_assistants, shared, invited) = match situation {
        "held back" => (false, true, false),
        "held back, shared with nobody" => (false, false, false),
        "open to assistants" => (true, true, false),
        "open to assistants, shared with nobody" => (true, false, false),
        "open to assistants, someone is invited" => (true, false, true),
        "open to assistants, private project may open it later" => {
            open(people, Some(AgreedAccess::Shared), Some(ProjectAccess::Private)).await?;
            (true, false, false)
        }
        "open to assistants, project members see it" => {
            open(people, Some(AgreedAccess::Shared), Some(ProjectAccess::Shared)).await?;
            (true, false, false)
        }
        "project members see it" => {
            open(people, Some(AgreedAccess::Shared), Some(ProjectAccess::Shared)).await?;
            (false, false, false)
        }
        "open to assistants, staff see it" => {
            open(people, Some(AgreedAccess::Internal), None).await?;
            (true, false, false)
        }
        "staff see it" => {
            open(people, Some(AgreedAccess::Internal), None).await?;
            (false, false, false)
        }
        "open to assistants, public from tomorrow" => {
            open_from(people, in_days(1), None).await?;
            (true, false, false)
        }
        "public from tomorrow" => {
            open_from(people, in_days(1), None).await?;
            (false, false, false)
        }
        "public since yesterday" => {
            open_from(people, in_days(-1), None).await?;
            (false, false, false)
        }
        "public since yesterday, but only project members see it" => {
            open_from(people, in_days(-1), Some(ProjectAccess::Shared)).await?;
            (false, false, false)
        }
        "public, but only project members see it" => {
            open(people, Some(AgreedAccess::Public), Some(ProjectAccess::Shared)).await?;
            (false, false, false)
        }
        "public" => {
            open(people, Some(AgreedAccess::Public), None).await?;
            (false, false, false)
        }
        other => panic!("say in `arrange_for_assistants` how a dataset gets into: {other}"),
    };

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
    invite(&dataset, "too-late@example.org", -1).await?;
    if invited {
        invite(&dataset, "invited@example.org", 1).await?;
    }

    Ok(())
}

async fn invite(dataset: &Dataset, email: &str, days: i64) -> laravel::Result<()> {
    create!(Invitation {
        dataset_id: dataset.id,
        email: email,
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
