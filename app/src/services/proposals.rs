//! Changes that an AI assistant has proposed. Text in one dataset could trick it into giving away another, so the owner
//! reads each change on a page and decides in the browser.

use laravel::auth::PersonalAccessToken;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, invalid};
use laravel::{cache, db};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::details::{self, Details, Settled};
use super::invitations::{self, Offer};
use super::openness::{self, Opening};
use super::{accounts, deletions, hex_sha256, tokens};
use crate::http::handlers::grants::{self, NewGrant};
use crate::models::{Dataset, DatasetVersion, Grant, Invitation, Project, Proposal, User};
use crate::policies::Visitor;
use crate::validation::reasons;

/// How long the owner has to decide.
const HOURS: i64 = 24;
/// More than this and nobody reads them.
const MOST_WAITING: usize = 20;
/// Then a proposal is removed, because it may hold an email address.
const KEPT_DAYS: i64 = 30;

/// What an assistant wants to do to a dataset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// `details` is a checked form, with only the fields that change.
    Edit {
        details: Value,
    },
    Share {
        email: String,
        expires_at: Option<Timestamp>,
    },
    /// Also ends an open invitation.
    StopSharing {
        email: String,
    },
    Delete,
}

/// What became of a proposal, for the assistant that made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    Confirmed,
    Declined,
    Expired,
}

/// Keeps a change until the owner decides. The caller has checked the change, and that the visitor may propose it.
pub async fn propose(visitor: &Visitor, dataset: &Dataset, change: &Change) -> laravel::Result<Proposal> {
    let user = visitor.account().ok_or_else(|| laravel::abort(404))?;
    let token = visitor.token_id().ok_or_else(|| laravel::abort(401))?;
    let change = serde_json::to_value(change)?;

    // Two calls at once would otherwise both count too few.
    cache::lock(&format!("proposals:{}", user.id), 30.seconds())?
        .block(5.seconds())
        .get(async || {
            let mut waiting = waiting_for(user).await?;
            let same = |proposal: &Proposal| {
                proposal.token_id == token && proposal.dataset_id == dataset.id && proposal.change == change
            };
            if let Some(index) = waiting.iter().position(same) {
                return Ok(waiting.swap_remove(index));
            }
            if waiting.len() >= MOST_WAITING {
                return Err(laravel::abort_with(
                    409,
                    format!(
                        "{MOST_WAITING} changes already wait for this person. They have to decide about some first."
                    ),
                ));
            }

            create!(Proposal {
                user_id: user.id,
                dataset_id: dataset.id,
                token_id: token,
                change: change.clone(),
                expires_at: laravel::now().plus(HOURS.hours()),
            })
            .await
        })
        .await
}

/// What waits for this person, newest first. Not what they may not do any more, and nothing from a token that has ended.
pub async fn waiting_for(user: &User) -> laravel::Result<Vec<Proposal>> {
    let mut waiting = Proposal::query()
        .filter(
            Proposal::user_id.eq(user.id)
                & Proposal::answered_at.is_null()
                & Proposal::expires_at.gt(laravel::now())
                & Proposal::dataset.exists_where(Dataset::managed_by(&Visitor::in_browser(Some(user.clone())))),
        )
        .order_by(Proposal::created_at.desc())
        .order_by(Proposal::id.desc())
        .get()
        .await?;
    if waiting.is_empty() {
        return Ok(waiting);
    }

    let tokens = PersonalAccessToken::of(user).await?;
    waiting.retain(|proposal| {
        tokens
            .iter()
            .any(|token| token.id == proposal.token_id && !tokens::has_expired(token))
    });

    Ok(waiting)
}

async fn waiting_or_404(user: &User, id: Uuid) -> laravel::Result<Proposal> {
    let waiting = waiting_for(user).await?;

    waiting
        .into_iter()
        .find(|proposal| proposal.id == id)
        .ok_or_else(|| laravel::abort(404))
}

/// For the assistant that made it. Everyone else gets 404.
pub async fn state(visitor: &Visitor, id: Uuid) -> laravel::Result<State> {
    let missing = || laravel::abort(404);
    let user = visitor.account().ok_or_else(missing)?;
    let token = visitor.token_id().ok_or_else(missing)?;
    let own = Proposal::id.eq(id) & Proposal::user_id.eq(user.id) & Proposal::token_id.eq(token);
    let proposal = Proposal::query().filter(own).first().await?.ok_or_else(missing)?;

    Ok(match proposal.confirmed {
        Some(true) => State::Confirmed,
        Some(false) => State::Declined,
        None if waiting_for(user).await?.iter().any(|other| other.id == id) => State::Waiting,
        None => State::Expired,
    })
}

/// Everything that the owner reads before they decide.
#[derive(Serialize)]
pub struct Shown {
    pub id: Uuid,
    /// The name of the assistant's token.
    token: String,
    created_at: Timestamp,
    dataset: Value,
    change: ShownChange,
    /// What the dataset holds, if more people will see it.
    opens: Option<Opens>,
    /// Why it cannot be confirmed now.
    blocked: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ShownChange {
    Edit {
        fields: Vec<Field>,
    },
    Share {
        email: String,
        expires_at: Option<Timestamp>,
        now: Access,
    },
    StopSharing {
        email: String,
        now: Access,
    },
    Delete {
        versions: u64,
        people: u64,
    },
}

#[derive(Serialize)]
struct Field {
    name: String,
    before: Value,
    after: Value,
}

/// How someone can open the dataset at the moment, through the owner alone.
#[derive(Serialize)]
struct Access {
    has_account: bool,
    has_access: bool,
    /// When that ends, if it does.
    until: Option<Timestamp>,
    is_invited: bool,
}

#[derive(Serialize)]
struct Opens {
    details: Settled,
    opening: Opening,
}

/// The page of a proposal, and a value that stands for it and for the state of the dataset.
pub async fn shown(user: &User, id: Uuid) -> laravel::Result<(Shown, String)> {
    let proposal = waiting_or_404(user, id).await?;

    let dataset = Dataset::find(proposal.dataset_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    describe(user, &proposal, &dataset).await
}

async fn describe(user: &User, proposal: &Proposal, dataset: &Dataset) -> laravel::Result<(Shown, String)> {
    let token = PersonalAccessToken::find(user, proposal.token_id).await?;
    let mut checked = Ok(());
    let (change, opens) = match serde_json::from_value(proposal.change.clone())? {
        Change::Edit { details } => {
            let form: Details = serde_json::from_value(details)?;
            let after = Settled::after(dataset, &form);
            checked = after.check(dataset, &form);
            let fields = differences(&Settled::of(dataset), &after)?;
            (ShownChange::Edit { fields }, None)
        }
        Change::Share { email, expires_at } => {
            let opens = Opens {
                details: Settled::of(dataset),
                opening: openness::opening(dataset).await?,
            };
            let now = access_of(dataset, &email).await?;
            let form = NewGrant { email, expires_at };
            checked = form.check(dataset, user);
            let NewGrant { email, expires_at } = form;
            (ShownChange::Share { email, expires_at, now }, Some(opens))
        }
        Change::StopSharing { email } => {
            let now = access_of(dataset, &email).await?;
            (ShownChange::StopSharing { email, now }, None)
        }
        Change::Delete => {
            let versions = DatasetVersion::query().filter(DatasetVersion::dataset_id.eq(dataset.id));
            let people = Grant::query().filter(Grant::dataset_id.eq(dataset.id) & Grant::active());
            let change = ShownChange::Delete {
                versions: versions.count().await?,
                people: people.count().await?,
            };
            (change, None)
        }
    };
    // The dataset or the time may have made a change impossible. The owner then reads why, and can still decline it.
    let blocked = match checked {
        Ok(()) => opens
            .as_ref()
            .and_then(|opens| opens.opening.unlisted)
            .map(str::to_owned),
        Err(error) => match error.downcast_ref::<InvalidInput>() {
            Some(invalid) => Some(reasons(invalid)),
            None => return Err(error),
        },
    };
    let shown = Shown {
        id: proposal.id,
        token: token.map(|token| token.name).unwrap_or_default(),
        created_at: proposal.created_at,
        dataset: json!({ "id": dataset.id, "title": dataset.title }),
        change,
        blocked,
        opens,
    };
    let seen = hex_sha256(&json!([shown, state_of(dataset).await?]).to_string());

    Ok((shown, seen))
}

/// Everything that decides who sees what, also what the page does not name.
async fn state_of(dataset: &Dataset) -> laravel::Result<Value> {
    let versions = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id))
        .order_by(DatasetVersion::number.asc())
        .get()
        .await?;
    let versions = versions
        .iter()
        .map(|version| json!([version.id, version.status, version.withdrawn_at]));
    let grants = Grant::query()
        .filter(Grant::dataset_id.eq(dataset.id))
        .order_by(Grant::id.asc())
        .get()
        .await?;
    let grants = grants.iter().map(|grant| json!([grant.user_id, grant.expires_at]));
    let invitations = Invitation::query()
        .filter(Invitation::dataset_id.eq(dataset.id))
        .order_by(Invitation::id.asc())
        .get()
        .await?;
    let invitations = invitations.iter().map(|invitation| {
        json!([
            invitation.email,
            invitation.access_until,
            invitation.expires_at,
            invitation.accepted_at
        ])
    });
    let project = match dataset.project_id {
        Some(id) => Project::find(id).await?.map(|project| project.access),
        None => None,
    };

    Ok(json!({
        "details": Settled::of(dataset),
        "level": [json!(dataset.agreed_access), json!(dataset.project_id), json!(project)],
        "open_to_assistants": dataset.open_to_assistants,
        "versions": versions.collect::<Vec<_>>(),
        "grants": grants.collect::<Vec<_>>(),
        "invitations": invitations.collect::<Vec<_>>(),
    }))
}

fn differences(before: &Settled, after: &Settled) -> laravel::Result<Vec<Field>> {
    let (Value::Object(before), Value::Object(mut after)) =
        (serde_json::to_value(before)?, serde_json::to_value(after)?)
    else {
        return Ok(Vec::new());
    };

    Ok(before
        .into_iter()
        .filter_map(|(name, before)| {
            let after = after.remove(&name)?;
            (before != after).then_some(Field { name, before, after })
        })
        .collect())
}

async fn access_of(dataset: &Dataset, email: &str) -> laravel::Result<Access> {
    let grant = grant_of(dataset.id, email).await?;
    let to_them = Invitation::dataset_id.eq(dataset.id) & Invitation::email.eq(email) & Invitation::open();

    Ok(Access {
        has_account: accounts::confirmed(email).await?.is_some(),
        has_access: grant.is_some(),
        until: grant.and_then(|grant| grant.expires_at),
        is_invited: Invitation::query().filter(to_them).exists().await?,
    })
}

async fn grant_of(dataset_id: Uuid, email: &str) -> laravel::Result<Option<Grant>> {
    Grant::query()
        .filter(Grant::dataset_id.eq(dataset_id) & Grant::active() & Grant::user.exists_where(User::email.eq(email)))
        .first()
        .await
}

#[laravel::input]
#[validate(authenticated)]
pub struct Answer {
    /// As the page got it.
    #[validate(required)]
    seen: String,
    /// The title of the dataset, before it is deleted.
    title: Option<String>,
}

/// Makes the change, if the dataset is still as the owner saw it. Returns what to tell them.
pub async fn confirm(visitor: &Visitor, id: Uuid, answer: Answer) -> laravel::Result<String> {
    let user = visitor.account().ok_or_else(|| laravel::abort(404))?;
    let dataset_id = waiting_or_404(user, id).await?.dataset_id;

    db::transaction(async |_| {
        // In the order of accepting an invitation and of deleting, or two of them could wait for each other.
        Invitation::query()
            .filter(Invitation::dataset_id.eq(dataset_id))
            .lock_for_update()
            .get()
            .await?;
        let mut dataset = Dataset::locked_or_404(dataset_id, Dataset::managed_by(visitor)).await?;
        Proposal::query()
            .filter(Proposal::id.eq(id))
            .lock_for_update()
            .first()
            .await?;
        // As it is now that nobody else can answer it.
        let mut proposal = waiting_or_404(user, id).await?;

        let (shown, seen) = describe(user, &proposal, &dataset).await?;
        if seen != answer.seen {
            invalid!(seen => "The dataset has changed in the meantime. Look at everything again before you decide.");
        }
        if let Some(reason) = shown.blocked {
            invalid!(seen => reason);
        }

        update!(proposal {
            answered_at: laravel::now(),
            confirmed: true,
        })
        .await?;

        let change = serde_json::from_value(proposal.change.clone())?;
        make(visitor, user, &mut dataset, change, answer.title.as_deref()).await
    })
    .await
}

/// Does what the page for the same change does.
async fn make(
    visitor: &Visitor,
    owner: &User,
    dataset: &mut Dataset,
    change: Change,
    title: Option<&str>,
) -> laravel::Result<String> {
    Ok(match change {
        Change::Edit { details } => {
            details::save(visitor, dataset, serde_json::from_value(details)?).await?;
            format!("“{}” has been changed.", dataset.title)
        }
        Change::Share { email, expires_at } => {
            let form = NewGrant { email, expires_at };
            form.check(dataset, owner)?;
            match grants::give_to(dataset, &form).await? {
                Some(person) => format!("{} can now see “{}”.", person.name, dataset.title),
                None => {
                    let offer = Offer {
                        dataset,
                        owner,
                        access_until: form.expires_at,
                    };
                    invitations::invite(&form.email, Some(offer)).await?;
                    format!("We've sent an invitation to {}.", form.email)
                }
            }
        }
        Change::StopSharing { email } => {
            match grant_of(dataset.id, &email).await? {
                Some(grant) => grants::take_back(dataset, i64::try_from(grant.id)?).await?,
                None => invitations::close(dataset.id, &email).await?,
            }
            format!("{email} has no access to “{}” from you any more.", dataset.title)
        }
        Change::Delete => {
            deletions::confirm(dataset, title.unwrap_or_default())?;
            deletions::delete(dataset).await?;
            format!("“{}” has been deleted.", dataset.title)
        }
    })
}

pub async fn decline(user: &User, id: Uuid) -> laravel::Result<()> {
    waiting_or_404(user, id).await?;
    // A click on the other button may have been faster.
    let open = Proposal::id.eq(id) & Proposal::answered_at.is_null();
    let declined = update!(Proposal::query().filter(open) {
        answered_at: laravel::now(),
        confirmed: false,
    })
    .await?;
    if declined == 0 {
        return Err(laravel::abort(404));
    }

    Ok(())
}

/// Removes old proposals, whatever became of them. Returns how many.
pub async fn remove_old() -> laravel::Result<u64> {
    Proposal::query()
        .filter(Proposal::created_at.lt(laravel::now().minus(KEPT_DAYS.days())))
        .delete()
        .await
}
