//! Changes that an AI assistant has proposed. Text in one dataset could trick it into giving away another, so the owner
//! reads each change on a page and decides in the browser.

use laravel::auth::PersonalAccessToken;
use laravel::lang;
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
use super::openness::{self, OpenVersion, Opening, Wish};
use super::{accounts, deletions, hex_sha256, reviews, tokens, versions};
use crate::http::handlers::grants::{self, NewGrant};
use crate::models::{
    AdminOpening, AgreedAccess, Dataset, DatasetKind, DatasetVersion, Grant, GrantRole, Invitation, Project,
    ProjectAccess, Proposal, User,
};
use crate::policies::{Offered, SeenBy, Visitor};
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
    /// Only to see it. The owner makes someone an editor, or shares it with a group, on the page of the dataset.
    Share {
        email: String,
        expires_at: Option<Timestamp>,
    },
    /// Also ends an open invitation.
    StopSharing {
        email: String,
    },
    Release {
        version_id: Uuid,
    },
    /// For everyone, at once. The owner chooses another level, a project or a date on the page of the dataset.
    Publish,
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
                    lang::get!(
                        ":count changes already wait for this person. They have to decide about some first.",
                        count = MOST_WAITING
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
    Release {
        now: Level,
        version: OpenVersion,
        /// A newer version is released already, and stays the one that people see first.
        is_older: bool,
    },
    Publish {
        now: Level,
        /// What its project lets others see at most, if it is in one.
        project: Option<ProjectAccess>,
    },
    Delete {
        versions: u64,
        people: u64,
        groups: u64,
    },
}

/// Who sees the dataset, now or later, apart from the people that it is shared with.
#[derive(Serialize)]
struct Level {
    seen_by: SeenBy,
    agreed_access: Option<AgreedAccess>,
    public_from: Option<Timestamp>,
    on_request: Option<Offered>,
}

#[derive(Serialize)]
struct Field {
    name: String,
    before: Value,
    after: Value,
}

/// What the owner lets someone do at the moment, not counting groups and projects.
#[derive(Serialize)]
struct Access {
    has_account: bool,
    /// Empty if the dataset is not shared with them.
    role: Option<GrantRole>,
    /// When that ends, if it does.
    until: Option<Timestamp>,
    /// What they may do once they accept an open invitation.
    invited_as: Option<GrantRole>,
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
    let mut blocked = None;
    let (change, opens) = match serde_json::from_value(proposal.change.clone())? {
        Change::Edit { details } => {
            let form: Details = serde_json::from_value(details)?;
            let after = Settled::after(dataset, &form);
            blocked = reason(after.check(dataset, &form))?.or_else(|| {
                // This page could not say how many photos that opens.
                let opens = after.changes_licence_of_photos(dataset);
                opens.then(|| lang::get!("Change the licence of a collection of photos on its own page."))
            });
            let fields = differences(&Settled::of(dataset), &after)?;
            (ShownChange::Edit { fields }, None)
        }
        Change::Share { email, expires_at } => {
            let opens = Opens {
                details: Settled::of(dataset),
                opening: openness::opening(dataset).await?,
            };
            let now = access_of(dataset, &email).await?;
            blocked = reason(to_see(&email, expires_at).check(user, dataset.kind))?
                .or_else(|| opens.opening.unlisted.clone());
            (ShownChange::Share { email, expires_at, now }, Some(opens))
        }
        Change::StopSharing { email } => {
            let now = access_of(dataset, &email).await?;
            (ShownChange::StopSharing { email, now }, None)
        }
        Change::Release { version_id } => {
            let version = DatasetVersion::find(version_id)
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            let contents = openness::contents(&version).await?;
            blocked = if version.released_at.is_some() {
                Some(lang::get!("This version is released already."))
            } else {
                versions::unreleasable(&version)
                    .or_else(|| contents.unread.then(openness::unread_reason))
                    .or(reviews::needed_to_release(dataset).await?)
            };
            let newest = DatasetVersion::newest_shown(dataset.id).await?;
            let change = ShownChange::Release {
                now: level_of(dataset).await?,
                version: contents,
                is_older: newest.is_some_and(|newest| newest.number > version.number),
            };
            (change, None)
        }
        Change::Publish => {
            let opens = Opens {
                details: Settled::of(dataset),
                opening: openness::opening(dataset).await?,
            };
            let owner = Visitor::in_browser(Some(user.clone()));
            blocked = openness::unopenable(&owner, dataset)
                .await?
                .or(opens.opening.blocked.clone())
                .or(opens.opening.blocked_for_everyone.clone())
                .or(reviews::reviewers().await?.as_ref().map(reviews::needed));
            let change = ShownChange::Publish {
                now: level_of(dataset).await?,
                project: project_access(dataset).await?,
            };
            (change, Some(opens))
        }
        Change::Delete => {
            let versions = DatasetVersion::query().filter(DatasetVersion::dataset_id.eq(dataset.id));
            let grants = Grant::query().filter(Grant::dataset_id.eq(dataset.id) & Grant::active());
            let groups = grants.clone().filter(Grant::group_id.is_not_null());
            let people = grants.filter(Grant::user_id.is_not_null());
            let change = ShownChange::Delete {
                versions: versions.count().await?,
                people: people.count().await?,
                groups: groups.count().await?,
            };
            (change, None)
        }
    };
    let shown = Shown {
        id: proposal.id,
        token: token.map(|token| token.name).unwrap_or_default(),
        created_at: proposal.created_at,
        dataset: json!({
            "id": dataset.id,
            "title": dataset.title,
            "is_collection": dataset.kind == DatasetKind::Images,
        }),
        change,
        blocked,
        opens,
    };
    let seen = hex_sha256(&json!([shown, state_of(dataset).await?]).to_string());

    Ok((shown, seen))
}

/// The dataset or the time may have made a change impossible. The owner then reads why, and can still decline it.
fn reason(checked: laravel::Result<()>) -> laravel::Result<Option<String>> {
    match checked {
        Ok(()) => Ok(None),
        Err(error) => match error.downcast_ref::<InvalidInput>() {
            Some(invalid) => Ok(Some(reasons(invalid))),
            None => Err(error),
        },
    }
}

async fn level_of(dataset: &Dataset) -> laravel::Result<Level> {
    let (agreed_access, public_from) = dataset.agreed_now();

    Ok(Level {
        seen_by: dataset.seen_by().await?,
        agreed_access,
        public_from,
        on_request: dataset.offered().await?,
    })
}

pub(super) async fn project_access(dataset: &Dataset) -> laravel::Result<Option<ProjectAccess>> {
    Ok(match dataset.project_id {
        Some(id) => Project::find(id).await?.map(|project| project.access),
        None => None,
    })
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
        .map(|version| json!([version.id, version.status, version.withdrawn_at, version.released_at]));
    let grants = Grant::query()
        .filter(Grant::dataset_id.eq(dataset.id))
        .order_by(Grant::id.asc())
        .get()
        .await?;
    let grants = grants
        .iter()
        .map(|grant| json!([grant.user_id, grant.group_id, grant.role, grant.expires_at]));
    let invitations = Invitation::query()
        .filter(Invitation::dataset_id.eq(dataset.id))
        .order_by(Invitation::id.asc())
        .get()
        .await?;
    let invitations = invitations.iter().map(|invitation| {
        json!([
            invitation.email,
            invitation.role,
            invitation.access_until,
            invitation.expires_at,
            invitation.accepted_at
        ])
    });
    let openings = AdminOpening::query()
        .filter(AdminOpening::dataset_id.eq(dataset.id))
        .order_by(AdminOpening::id.asc())
        .get()
        .await?;
    let openings = openings
        .iter()
        .map(|opening| json!([opening.user_id, opening.expires_at]));
    let project = project_access(dataset).await?;

    Ok(json!({
        "details": Settled::of(dataset),
        "level": [json!(dataset.agreed_now()), json!(dataset.on_request), json!(dataset.project_id), json!(project)],
        "open_to_assistants": dataset.open_to_assistants,
        "versions": versions.collect::<Vec<_>>(),
        "grants": grants.collect::<Vec<_>>(),
        "invitations": invitations.collect::<Vec<_>>(),
        "openings": openings.collect::<Vec<_>>(),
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
    let invitation = Invitation::query().filter(to_them).first().await?;

    Ok(Access {
        has_account: accounts::confirmed(email).await?.is_some(),
        role: grant.as_ref().map(|grant| grant.role),
        until: grant.and_then(|grant| grant.expires_at),
        invited_as: invitation.map(|invitation| invitation.role),
    })
}

/// The form that the page of the dataset would send for this share.
fn to_see(email: &str, expires_at: Option<Timestamp>) -> NewGrant {
    NewGrant {
        email: Some(email.to_owned()),
        group: None,
        role: GrantRole::Viewer,
        expires_at,
    }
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
    /// The word `delete`, before a dataset is deleted.
    confirmation: Option<String>,
    /// That everyone may see what is listed, before a dataset becomes public.
    #[serde(default)]
    confirmed: bool,
}

/// Makes the change, if the dataset is still as the owner saw it. Returns what to tell them.
pub async fn confirm(visitor: &Visitor, id: Uuid, answer: Answer) -> laravel::Result<String> {
    let user = visitor.account().ok_or_else(|| laravel::abort(404))?;
    let dataset_id = waiting_or_404(user, id).await?.dataset_id;
    let project_id = Dataset::find(dataset_id).await?.and_then(|dataset| dataset.project_id);

    db::transaction(async |_| {
        // The project comes before everything else, as when it is deleted. If the dataset moves to another one in the
        // meantime, it is no longer as the owner saw it.
        if let Some(project_id) = project_id {
            Project::query()
                .filter(Project::id.eq(project_id))
                .lock_for_update()
                .first()
                .await?;
        }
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
            invalid!(seen => lang::get!("The dataset has changed in the meantime. Look at everything again before you decide."));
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
        // On the heap, because it holds the work of every change, and requests reach it through many layers.
        Box::pin(make(visitor, user, &mut dataset, change, &answer)).await
    })
    .await
}

/// Does what the page for the same change does.
async fn make(
    visitor: &Visitor,
    owner: &User,
    dataset: &mut Dataset,
    change: Change,
    answer: &Answer,
) -> laravel::Result<String> {
    Ok(match change {
        Change::Edit { details } => {
            details::save(visitor, dataset, serde_json::from_value(details)?).await?;
            lang::get!("“:title” has been changed.", title = dataset.title)
        }
        Change::Share { email, expires_at } => {
            let form = to_see(&email, expires_at);
            form.check(owner, dataset.kind)?;
            match grants::give_to(visitor, dataset, &form).await? {
                Some(person) => lang::get!(":name can now see “:title”.", name = person.name, title = dataset.title),
                None => {
                    let offer = Offer {
                        dataset,
                        owner,
                        role: form.role,
                        access_until: expires_at,
                    };
                    invitations::invite(&email, Some(offer)).await?;
                    lang::get!("We've sent an invitation to :email.", email = email)
                }
            }
        }
        Change::StopSharing { email } => {
            match grant_of(dataset.id, &email).await? {
                Some(grant) => grants::take_back(visitor, dataset, i64::try_from(grant.id)?).await?,
                None => invitations::close(dataset.id, &email).await?,
            }
            lang::get!(
                "You do not share “:title” with :email any more. Access through a group or a project stays.",
                title = dataset.title,
                email = email
            )
        }
        Change::Release { version_id } => {
            let version = DatasetVersion::find(version_id)
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            let released = versions::release(visitor, &version).await?;
            lang::get!(
                "Version :number of “:title” is released.",
                number = released.number,
                title = dataset.title
            )
        }
        Change::Publish => {
            let opening = openness::opening(dataset).await?;
            let wish = Wish::for_everyone(dataset, &opening, answer.confirmed);
            openness::change(visitor, dataset.id, wish).await?;
            if dataset.seen_by().await? == SeenBy::Everyone {
                lang::get!("“:title” is public now.", title = dataset.title)
            } else {
                lang::get!(
                    "“:title” becomes public as soon as its project is.",
                    title = dataset.title
                )
            }
        }
        Change::Delete => {
            deletions::confirm(answer.confirmation.as_deref().unwrap_or_default())?;
            deletions::delete(dataset).await?;
            lang::get!("“:title” has been deleted.", title = dataset.title)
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
