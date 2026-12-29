//! Lets someone else look at a dataset before everyone gets it, while the setting `reviewers` names a group.
//!
//! `openness` and `versions` ask here before they open something to everyone, so that no page, program or assistant can
//! leave it out. They call `send` instead, and `decide` calls them again once someone has approved.

use laravel::db::{self, Condition};
use laravel::feature;
use laravel::lang;
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::{InvalidInput, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::details::Settled;
use super::openness::{self, Agreement};
use super::{hex_sha256, proposals, versions};
use crate::models::{Dataset, DatasetKind, DatasetVersion, Group, GroupMember, Project, ProjectAccess, Review, User};
use crate::policies::Visitor;
use crate::settings::{self, Reviewers};
use crate::validation::{Storable, reasons};

const PER_PAGE: u64 = 20;

/// What is done once someone approves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Wanted {
    Open(Agreement),
    Release { version_id: Uuid },
}

/// The group that has to look at what goes to everyone. Without the setting, nobody has to.
pub async fn reviewers() -> laravel::Result<Option<Reviewers>> {
    feature::value(settings::reviewers).await
}

/// What an owner reads who has not sent it yet.
pub fn needed(reviewers: &Reviewers) -> String {
    lang::get!(
        "Someone from “:group” has to look at this before everyone gets it. Send it to them first.",
        group = reviewers.group()
    )
}

/// Why a new version of this dataset cannot be released without a review, if it cannot.
pub async fn needed_to_release(dataset: &Dataset) -> laravel::Result<Option<String>> {
    if !dataset.is_meant_for_everyone() {
        return Ok(None);
    }

    Ok(reviewers().await?.as_ref().map(needed))
}

/// Accounts that may review for a group they are in, unless the dataset is their own.
fn may_review() -> Condition {
    User::is_admin.eq(false) & User::email_verified_at.is_not_null() & User::disabled_at.is_null()
}

/// Whether there is anyone who can review.
pub async fn has_people(reviewers: &Reviewers) -> laravel::Result<bool> {
    let able = Group::members.exists_where(GroupMember::user.exists_where(may_review()));

    Group::query()
        .filter(Group::name.eq(reviewers.group()) & able)
        .exists()
        .await
}

/// Whether someone in the group neither owns nor edits the dataset.
async fn can_review(group: &Group, dataset: &Dataset) -> laravel::Result<bool> {
    let members = GroupMember::query()
        .filter(GroupMember::group_id.eq(group.id))
        .pluck(GroupMember::user_id)
        .await?;
    let able = User::query()
        .filter(User::id.is_in(members) & may_review())
        .get()
        .await?;
    for person in able {
        let theirs = Dataset::id.eq(dataset.id) & Dataset::edited_by(&Visitor::in_browser(Some(person)));
        if !Dataset::query().filter(theirs).exists().await? {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Stores what the owner wants, so that the reviewers see the dataset until one of them decides. The caller holds the
/// dataset, and has checked that the owner may do this and that it can be done.
pub async fn send(owner: &User, dataset: &Dataset, wanted: &Wanted, note: Option<&str>) -> laravel::Result<()> {
    let group = match reviewers().await? {
        // Nobody deletes it until the review is stored.
        Some(name) => {
            let named = Group::query().filter(Group::name.eq(name.group()));
            named.lock_for_update().first().await?
        }
        None => None,
    };
    let Some(group) = group else {
        invalid!(review => lang::get!("Nobody can review this at the moment. Ask the administrators."));
    };
    if !can_review(&group, dataset).await? {
        invalid!(review => lang::get!("Nobody can review this at the moment. Ask the administrators."));
    }
    let waiting = Review::dataset_id.eq(dataset.id) & Review::waiting();
    if Review::query().filter(waiting).exists().await? {
        invalid!(review => lang::get!("This dataset waits for a review already. Take that back first."));
    }

    let version_id = match wanted {
        Wanted::Open(_) => None,
        Wanted::Release { version_id } => Some(*version_id),
    };
    let wish = serde_json::to_value(wanted)?;
    create!(Review {
        dataset_id: dataset.id,
        group_id: group.id,
        version_id: version_id,
        asked_by: owner.id,
        seen: state(dataset, version_id, &wish).await?,
        wish: wish,
        note: note.map(str::to_owned),
    })
    .await?;

    Ok(())
}

/// Ends a review that nobody has decided, when its owner takes it back or what they wanted makes no sense any more.
/// Returns whether there was one. The caller holds the dataset.
pub async fn end(dataset_id: Uuid) -> laravel::Result<bool> {
    let waiting = Review::dataset_id.eq(dataset_id) & Review::waiting();

    Ok(Review::query().filter(waiting).delete().await? > 0)
}

/// `end` for a version whose release was sent and that is released without it, or withdrawn.
pub async fn end_for_version(version_id: Uuid) -> laravel::Result<()> {
    let waiting = Review::version_id.eq(version_id) & Review::waiting();
    Review::query().filter(waiting).delete().await?;

    Ok(())
}

/// `end` for the datasets that their owners want to put into a project, which is being deleted.
/// The caller holds only the project. That is enough, because sending and deciding hold it too. Two projects deleted at
/// the same moment can stop each other in rare cases; then one person has to try again.
pub async fn end_for_project(project_id: Uuid) -> laravel::Result<()> {
    db::query!("DELETE FROM reviews WHERE approved IS NULL AND wish ->> 'project_id' = {project_id}::text")
        .delete()
        .await?;

    Ok(())
}

/// `end` for the owner. A decision that was faster stays.
pub async fn take_back(owner: &Visitor, review: &Review) -> laravel::Result<()> {
    db::transaction(async |_| {
        Dataset::locked_or_404(review.dataset_id, Dataset::managed_by(owner)).await?;
        let waiting = Review::id.eq(review.id) & Review::waiting();
        if Review::query().filter(waiting).delete().await? == 0 {
            invalid!(review => lang::get!("Someone has decided about this already."));
        }

        Ok(())
    })
    .await
}

/// Everything that an approval counts for: what the owner wants, and the details, the level and the versions that everyone
/// would get. Not the photos of a collection, because someone checks each one that comes later, and not how a map looks.
async fn state(dataset: &Dataset, version_id: Option<Uuid>, wish: &Value) -> laravel::Result<Value> {
    // The project that it goes to can be another one.
    let next_project = match wish["project_id"].as_str().and_then(|id| id.parse::<Uuid>().ok()) {
        Some(id) => Project::find(id).await?.map(|project| project.access),
        None => None,
    };
    let versions = if dataset.kind == DatasetKind::Images {
        Vec::new()
    } else {
        let mut opens = DatasetVersion::released_at.is_not_null();
        if let Some(id) = version_id {
            opens |= DatasetVersion::id.eq(id);
        }
        DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(dataset.id) & opens)
            .order_by(DatasetVersion::number.asc())
            .get()
            .await?
    };
    let versions: Vec<_> = versions
        .iter()
        .map(|version| json!([version.id, version.withdrawn_at, version.released_at]))
        .collect();

    Ok(json!({
        "wish": wish,
        "details": Settled::of(dataset),
        "terms": dataset.terms,
        "level": [
            dataset.agreed_access,
            dataset.public_from,
            dataset.on_request,
            dataset.project_id,
            proposals::project_access(dataset).await?,
            next_project,
        ],
        "versions": versions,
    }))
}

/// A value that stands for the state of the dataset, for whoever is about to decide.
pub async fn seen(review: &Review, dataset: &Dataset) -> laravel::Result<String> {
    let state = state(dataset, review.version_id, &review.wish).await?;

    Ok(hex_sha256(&state.to_string()))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(required)]
    approved: Option<bool>,
    /// As the page got it. Only an approval needs it.
    seen: Option<String>,
    /// Why not, or what else the owner should know.
    #[validate(max_length(1000), Storable)]
    answer: Option<String>,
}

impl Decision {
    pub fn is_approval(&self) -> bool {
        self.approved == Some(true)
    }
}

/// Approves a review, and does at once what the owner wanted, or refuses it. Only the first decision counts.
pub async fn decide(reviewer: &Visitor, review: &Review, decision: Decision) -> laravel::Result<()> {
    let approved = decision.approved.ok_or_else(|| laravel::abort(422))?;
    if !approved && decision.answer.is_none() {
        invalid!(answer => lang::get!("Tell the owner why."));
    }
    let person = reviewer.account().ok_or_else(|| laravel::abort(404))?;
    let wanted: Wanted = serde_json::from_value(review.wish.clone())?;

    db::transaction(async |_| {
        // The project before the dataset, as when the owner changes who sees it.
        if let Wanted::Open(Agreement {
            project_id: Some(id), ..
        }) = &wanted
        {
            Project::query()
                .filter(Project::id.eq(*id))
                .lock_for_update()
                .first()
                .await?;
        }
        let dataset = Dataset::locked_or_404(review.dataset_id, Dataset::reviewed_by(reviewer)).await?;
        // As it is now that nobody else can decide.
        let theirs = Review::id.eq(review.id) & Review::waits_for(reviewer);
        let mut review = Review::query()
            .filter(theirs)
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let state = state(&dataset, review.version_id, &review.wish).await?;
        if approved && decision.seen.as_deref() != Some(hex_sha256(&state.to_string()).as_str()) {
            invalid!(seen => lang::get!("The dataset has changed in the meantime. Look at everything again before you decide."));
        }

        update!(review {
            approved: Some(approved),
            answer: decision.answer.clone(),
            seen: state,
            decided_by: person.id,
            decided_at: laravel::now(),
        })
        .await?;
        tracing::info!(review.id = %review.id, by = person.id, approved, "review decided");

        if approved {
            let owner = User::find_or_fail(dataset.owner_id).await?;
            // On the heap, because one transaction in another needs more stack than a debug build has.
            Box::pin(carry_out(&Visitor::in_browser(Some(owner)), dataset.id, wanted.clone())).await?;
        }

        Ok(())
    })
    .await
}

/// Does what was approved, with the rights of the owner. If they could not do it any more, the reviewer reads that.
async fn carry_out(owner: &Visitor, dataset_id: Uuid, wanted: Wanted) -> laravel::Result<()> {
    let done = match wanted {
        Wanted::Open(agreement) => openness::open_reviewed(owner, dataset_id, agreement).await,
        Wanted::Release { version_id } => versions::release_reviewed(owner, dataset_id, version_id).await,
    };

    done.or_else(|error| {
        let reason = match error.downcast_ref::<InvalidInput>() {
            Some(invalid) => reasons(invalid),
            None if [404, 409].contains(&error.status().as_u16()) => error.to_string(),
            None => return Err(error),
        };
        invalid!(seen => lang::get!("This cannot be done as it was sent. Its owner has to send it again. (:reason)", reason = reason));
    })
}

/// Why a project cannot be opened to everyone now: it holds datasets whose owners agreed to that before anyone reviewed.
/// The caller holds the project.
pub async fn blocks_project(project: &Project, access: ProjectAccess) -> laravel::Result<Option<String>> {
    if access != ProjectAccess::Public || project.access == ProjectAccess::Public || reviewers().await?.is_none() {
        return Ok(None);
    }
    let unreviewed =
        Dataset::project_id.eq(project.id) & Dataset::meant_for_everyone() & Dataset::reviewed_at.is_null();
    let is_blocked = Dataset::query().filter(unreviewed).exists().await?;

    Ok(is_blocked.then(|| {
        lang::get!("This project holds datasets that everyone would get and that nobody has reviewed. Their owners have to send them for a review first.")
    }))
}

/// How many reviews wait for this person.
pub async fn count_waiting(visitor: &Visitor) -> laravel::Result<u64> {
    let Some(person) = visitor.account() else {
        return Ok(0);
    };
    // Every page asks for this. Few people are in a group that reviews, so nearly everyone is done here.
    let groups = GroupMember::query()
        .filter(GroupMember::user_id.eq(person.id))
        .pluck(GroupMember::group_id)
        .await?;
    if groups.is_empty() {
        return Ok(0);
    }

    Review::query()
        .filter(Review::group_id.is_in(groups) & Review::waits_for(visitor))
        .count()
        .await
}

/// Whether this person is about to decide about the dataset.
pub async fn waits_for(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<bool> {
    Review::query()
        .filter(Review::dataset_id.eq(dataset.id) & Review::waits_for(visitor))
        .exists()
        .await
}

/// What waits for this person, the oldest first, with what everyone would get.
pub async fn waiting_for(visitor: &Visitor) -> laravel::Result<Paginator<Value>> {
    let waiting = Review::query()
        .with(Review::dataset)
        .filter(Review::waits_for(visitor))
        .order_by(Review::created_at.asc())
        .order_by(Review::id.asc())
        .paginate(PER_PAGE)
        .await?;
    let mut shown = Vec::new();
    for review in waiting.items() {
        shown.push(for_reviewer(review).await?);
    }
    let mut shown = shown.into_iter();

    Ok(waiting.map(|_| shown.next().unwrap_or_default()))
}

async fn for_reviewer(review: &Review) -> laravel::Result<Value> {
    let dataset = &review.dataset;
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let state = state(dataset, review.version_id, &review.wish).await?;
    let (versions, photos) = match review.version_id {
        Some(id) => {
            let version = DatasetVersion::find_or_fail(id).await?;
            (vec![openness::contents(&version).await?], None)
        }
        None => {
            let opening = openness::opening(dataset).await?;
            (opening.versions, opening.photos)
        }
    };

    Ok(json!({
        "id": review.id,
        "dataset": { "id": dataset.id, "title": dataset.title },
        "owner": owner.name,
        "asks": asks(review).await?,
        "note": review.note,
        "created_at": review.created_at,
        "versions": versions,
        "photos": photos,
        // Since the owner has sent it.
        "has_changed": review.seen != state,
        "seen": hex_sha256(&state.to_string()),
    }))
}

/// What is done if someone approves.
async fn asks(review: &Review) -> laravel::Result<Value> {
    match serde_json::from_value(review.wish.clone())? {
        Wanted::Open(agreement) => agreement.shown().await,
        Wanted::Release { version_id } => {
            let version = DatasetVersion::find_or_fail(version_id).await?;
            Ok(json!({ "kind": "release", "number": version.number }))
        }
    }
}

/// The last thing that the owner has sent about this version, and what became of it. Without a version, what waits now,
/// whatever it is about, or else the last about who sees the dataset. Only for those who may edit the dataset.
pub async fn last(dataset: &Dataset, version: Option<&DatasetVersion>) -> laravel::Result<Option<Value>> {
    let about = match version {
        Some(version) => Review::version_id.eq(version.id),
        // Nothing else can be sent while one waits, so that is always the newest.
        None => Review::version_id.is_null() | Review::waiting(),
    };
    // What an earlier owner wrote is not for this one.
    let theirs = Review::dataset_id.eq(dataset.id) & Review::asked_by.eq(dataset.owner_id);
    let last = Review::query()
        .with(Review::group)
        .filter(theirs & about)
        .order_by(Review::created_at.desc())
        .order_by(Review::id.desc())
        .first()
        .await?;
    let Some(review) = last else {
        return Ok(None);
    };
    let is_over = match review.approved {
        // It was opened without a review since, or closed and opened again.
        Some(true) => version.is_none() && dataset.reviewed_at.is_none(),
        Some(false) => reviewers().await?.is_none(),
        None => false,
    };
    if is_over {
        return Ok(None);
    }
    let decided_by = match review.decided_by {
        Some(id) => User::find(id).await?.map(|person| person.name),
        None => None,
    };

    Ok(Some(json!({
        "id": review.id,
        "group": review.group.as_ref().map(|group| &group.name),
        "asks": asks(&review).await?,
        "note": review.note,
        "created_at": review.created_at,
        "approved": review.approved,
        "answer": review.answer,
        "decided_by": decided_by,
        "decided_at": review.decided_at,
    })))
}
