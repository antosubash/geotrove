//! The right that each person's AI assistant has in each situation of a dataset.
//!
//! `access-assistants.json` lists them. Write it by hand from the rules in `docs/plans/ai-access.md`,
//! never from what the code answers. A new situation also goes into `arrange_for_assistants`.

use std::collections::BTreeMap;

use app::models::{Dataset, Grant, Invitation, User};
use app::services::tokens::{self, Holder};
use laravel::auth::NewAccessToken;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

use super::People;
use super::levels::Right;

const LEVELS: &str = include_str!("../access-assistants.json");

/// The right of each person's assistant, by situation. A guest has no token, so no assistant either.
pub fn assistant_levels() -> BTreeMap<String, BTreeMap<String, Right>> {
    serde_json::from_str(LEVELS).expect("access-assistants.json gives every person a right")
}

/// Brings the dataset into a situation from `access-assistants.json`.
pub async fn arrange_for_assistants(situation: &str, people: &People) -> laravel::Result<()> {
    let mut dataset = people.dataset.clone();
    let (open, shared, invited) = match situation {
        "held back" => (false, true, false),
        "held back, shared with nobody" => (false, false, false),
        "open to assistants" => (true, true, false),
        "open to assistants, shared with nobody" => (true, false, false),
        "open to assistants, someone is invited" => (true, false, true),
        other => panic!("say in `arrange_for_assistants` how a dataset gets into: {other}"),
    };

    update!(dataset {
        open_to_assistants: open
    })
    .await?;
    if !shared {
        // The grant that is over stays: it opens nothing.
        Grant::query()
            .filter(Grant::dataset_id.eq(dataset.id) & Grant::user_id.ne(expired(people).id))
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

fn expired(people: &People) -> &User {
    people
        .everyone()
        .into_iter()
        .find_map(|(who, person)| person.filter(|_| who == "colleague with an expired grant"))
        .expect("one of the people")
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
