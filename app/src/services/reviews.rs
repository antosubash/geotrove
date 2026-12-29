//! Lets someone else look at a dataset, a map, a story or a dashboard before everyone gets it, while the setting
//! `reviewers` names a group.
//!
//! `openness`, `versions` and `publishing` ask here before they open something to everyone, so that no page, program or
//! assistant can leave it out. They call `send` instead, and `decide` calls them again once someone has approved.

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

use super::openness::{self, Agreement};
use super::review_subjects::{Subject, asks, parts_in, state_of_presentation};
use super::{hex_sha256, presentations, publishing, versions};
use crate::models::presentation::Content;
use crate::models::{Dataset, DatasetVersion, Group, GroupMember, Presentation, Project, ProjectAccess, Review, User};
use crate::policies::Visitor;
use crate::settings::{self, Reviewers};
use crate::validation::{Storable, reasons};

const PER_PAGE: u64 = 20;

/// What is done once someone approves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Wanted {
    Open(Agreement),
    Release {
        version_id: Uuid,
    },
    /// Of a presentation. The draft has this revision, or the review has ended.
    Publish {
        project_id: Uuid,
        revision: i32,
    },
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

/// Whether someone in the group neither owns it nor can change it.
async fn can_review(group: &Group, subject: &Subject) -> laravel::Result<bool> {
    let members = GroupMember::query()
        .filter(GroupMember::group_id.eq(group.id))
        .pluck(GroupMember::user_id)
        .await?;
    let able = User::query()
        .filter(User::id.is_in(members) & may_review())
        .get()
        .await?;
    for person in able {
        if !subject.is_theirs(person).await? {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Stores what the owner wants, so that the reviewers see it until one of them decides. The caller holds the dataset or
/// the presentation, and has checked that the owner may do this and that it can be done.
pub async fn send(
    owner: &User,
    subject: impl Into<Subject>,
    wanted: &Wanted,
    note: Option<&str>,
) -> laravel::Result<()> {
    let subject = subject.into();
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
    if !can_review(&group, &subject).await? {
        invalid!(review => lang::get!("Nobody can review this at the moment. Ask the administrators."));
    }
    let waiting = subject.reviews() & Review::waiting();
    if Review::query().filter(waiting).exists().await? {
        invalid!(review => subject.waits_already());
    }

    let version_id = match wanted {
        Wanted::Open(_) | Wanted::Publish { .. } => None,
        Wanted::Release { version_id } => Some(*version_id),
    };
    let wish = serde_json::to_value(wanted)?;
    let (dataset_id, presentation_id) = subject.ids();
    create!(Review {
        dataset_id: dataset_id,
        presentation_id: presentation_id,
        group_id: group.id,
        version_id: version_id,
        asked_by: owner.id,
        seen: subject.state(version_id, &wish).await?,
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

/// `end` for a presentation: its draft or its publishing changes. The caller holds it.
pub async fn end_for_presentation(presentation_id: Uuid) -> laravel::Result<()> {
    let waiting = Review::presentation_id.eq(presentation_id) & Review::waiting();
    Review::query().filter(waiting).delete().await?;

    Ok(())
}

/// Whether what waits of a presentation is to be published in this project.
pub async fn is_for_project(presentation_id: Uuid, project_id: Option<Uuid>) -> laravel::Result<bool> {
    let waiting = Review::presentation_id.eq(presentation_id) & Review::waiting();
    let review = Review::query().filter(waiting).first().await?;

    Ok(review
        .is_some_and(|review| review.wish["project_id"].as_str() == project_id.map(|id| id.to_string()).as_deref()))
}

/// `end` for what waits to be published in a project that is being deleted or is not public any more, where nobody has to
/// look at it. The caller holds the project, so nothing new is sent for it.
pub async fn end_publishing_in(project_id: Uuid) -> laravel::Result<()> {
    let waiting = db::query!(
        "SELECT presentation_id FROM reviews
        WHERE approved IS NULL AND presentation_id IS NOT NULL AND wish ->> 'project_id' = {project_id}::text"
    )
    .select_as::<Uuid>()
    .await?;
    // Before their reviews, as whoever saves a draft does. Also those that are published there, which the caller may
    // take down next, or two orders would mix.
    Presentation::query()
        .filter(Presentation::id.is_in(waiting.clone()) | Presentation::project_id.eq(project_id))
        .order_by(Presentation::id.asc())
        .lock_for_update()
        .get()
        .await?;
    db::query!(
        "DELETE FROM reviews
        WHERE approved IS NULL AND presentation_id IS NOT NULL AND wish ->> 'project_id' = {project_id}::text"
    )
    .delete()
    .await?;

    Ok(())
}

/// `end` for all that someone wants to put into a project, which is being deleted.
/// Of the datasets, the caller holds only the project. That is enough, because sending and deciding hold it too. Two
/// projects deleted at the same moment can stop each other in rare cases; then one person has to try again.
pub async fn end_for_project(project_id: Uuid) -> laravel::Result<()> {
    end_publishing_in(project_id).await?;
    db::query!("DELETE FROM reviews WHERE approved IS NULL AND wish ->> 'project_id' = {project_id}::text")
        .delete()
        .await?;

    Ok(())
}

/// `end` for the owner. A decision that was faster stays.
pub async fn take_back(owner: &Visitor, review: &Review) -> laravel::Result<()> {
    db::transaction(async |_| {
        if let Some(id) = review.dataset_id {
            Dataset::locked_or_404(id, Dataset::managed_by(owner)).await?;
        } else if let Some(id) = review.presentation_id {
            Presentation::locked_or_404(id, Presentation::written_by(owner)).await?;
        }
        let waiting = Review::id.eq(review.id) & Review::waiting();
        if Review::query().filter(waiting).delete().await? == 0 {
            invalid!(review => lang::get!("Someone has decided about this already."));
        }

        Ok(())
    })
    .await
}

/// A value that stands for the state of what the review is about, for whoever is about to decide.
pub async fn seen(review: &Review, subject: impl Into<Subject>) -> laravel::Result<String> {
    let state = subject.into().state(review.version_id, &review.wish).await?;

    Ok(stands_for(&state))
}

pub fn stands_for(state: &Value) -> String {
    hex_sha256(&state.to_string())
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
        invalid!(answer => lang::get!("Say why."));
    }
    let person = reviewer.account().ok_or_else(|| laravel::abort(404))?;
    let wanted: Wanted = serde_json::from_value(review.wish.clone())?;

    db::transaction(async |_| {
        // The project before the dataset or the presentation, as when the owner changes who sees it.
        if let Wanted::Open(Agreement {
            project_id: Some(id), ..
        })
        | Wanted::Publish { project_id: id, .. } = &wanted
        {
            Project::query()
                .filter(Project::id.eq(*id))
                .lock_for_update()
                .first()
                .await?;
        }
        let subject = Subject::held_for(reviewer, review).await?;
        // As it is now that nobody else can decide.
        let theirs = Review::id.eq(review.id) & Review::waits_for(reviewer);
        let mut review = Review::query()
            .filter(theirs)
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let state = subject.state(review.version_id, &review.wish).await?;
        if approved && decision.seen.as_deref() != Some(stands_for(&state).as_str()) {
            invalid!(seen => subject.has_changed());
        }

        update!(review {
            approved: Some(approved),
            answer: decision.answer.clone(),
            seen: state.clone(),
            decided_by: person.id,
            decided_at: laravel::now(),
        })
        .await?;
        tracing::info!(review.id = %review.id, by = person.id, approved, "review decided");

        if approved {
            let owner = Visitor::in_browser(Some(User::find_or_fail(subject.owner_id()).await?));
            // On the heap, because one transaction in another needs more stack than a debug build has.
            Box::pin(carry_out(&owner, &subject, wanted.clone(), &state)).await?;
        }

        Ok(())
    })
    .await
}

/// Does what was approved, with the rights of the owner. If they could not do it any more, the reviewer reads that.
async fn carry_out(owner: &Visitor, subject: &Subject, wanted: Wanted, state: &Value) -> laravel::Result<()> {
    let done = match (subject, wanted) {
        (Subject::Dataset(dataset), Wanted::Open(agreement)) => {
            openness::open_reviewed(owner, dataset.id, agreement).await
        }
        (Subject::Dataset(dataset), Wanted::Release { version_id }) => {
            versions::release_reviewed(owner, dataset.id, version_id).await
        }
        (Subject::Presentation(made), Wanted::Publish { project_id, revision }) => {
            publishing::publish_reviewed(owner, made.id, project_id, revision, parts_in(state)).await
        }
        _ => Err(laravel::abort(404)),
    };

    done.or_else(|error| {
        let reason = match error.downcast_ref::<InvalidInput>() {
            Some(invalid) => reasons(invalid),
            None if [404, 409].contains(&error.status().as_u16()) => error.to_string(),
            None => return Err(error),
        };
        invalid!(seen => lang::get!("This cannot be done as it was sent. It has to be sent again. (:reason)", reason = reason));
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
        .with((Review::dataset, Review::presentation))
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
    let (dataset, presentation) = (review.dataset.as_ref(), review.presentation.as_ref());
    let mut shown = json!({
        "id": review.id,
        "asks": asks(review).await?,
        "note": review.note,
        "created_at": review.created_at,
    });
    if let Some(presentation) = presentation {
        // Its page shows the rest, and there the reviewer decides.
        shown["owner"] = json!(User::find_or_fail(presentation.author_id).await?.name);
        shown["presentation"] = json!({ "kind": presentation.kind, "title": presentation.draft["title"] });
        return Ok(shown);
    }
    let dataset = dataset.ok_or_else(|| laravel::abort(404))?;
    let state = Subject::from(dataset).state(review.version_id, &review.wish).await?;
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
    shown["owner"] = json!(User::find_or_fail(dataset.owner_id).await?.name);
    shown["dataset"] = json!({ "id": dataset.id, "title": dataset.title });
    shown["versions"] = json!(versions);
    shown["photos"] = json!(photos);
    // Since the owner has sent it.
    shown["has_changed"] = json!(review.seen != state);
    shown["seen"] = json!(stands_for(&state));

    Ok(shown)
}

/// The draft that a review is about, as guests would get it, and what its reviewer reads beside it. Both come from one
/// reading, so that an approval counts for what the page shows.
pub async fn draft_in(review: &Review) -> laravel::Result<(Presentation, Content, Value)> {
    let id = review.presentation_id.ok_or_else(|| laravel::abort(404))?;
    let presentation = Presentation::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    let content = presentations::seen_by_guests(presentation.draft_content()?).await?;
    let state = state_of_presentation(&content, &review.wish)?;
    let author = User::find_or_fail(presentation.author_id).await?;
    let shown = json!({
        "id": review.id,
        "owner": author.name,
        "asks": asks(review).await?,
        "note": review.note,
        "created_at": review.created_at,
        "has_changed": review.seen != state,
        "seen": stands_for(&state),
    });

    Ok((presentation, content, shown))
}

/// The last thing that the owner has sent about this version, and what became of it. Without a version, what waits now,
/// whatever it is about, or else the last about who sees the dataset. Only for those who may edit the dataset.
pub async fn last(dataset: &Dataset, version: Option<&DatasetVersion>) -> laravel::Result<Option<Value>> {
    let about = match version {
        Some(version) => Review::version_id.eq(version.id),
        // Nothing else can be sent while one waits, so that is always the newest.
        None => Review::version_id.is_null() | Review::waiting(),
    };
    // It was opened without a review since, or closed and opened again.
    let is_reviewed = version.is_some() || dataset.reviewed_at.is_some();

    last_about(dataset, about, is_reviewed).await
}

/// The last thing that the author has sent of a presentation, and what became of it. Only for the author.
pub async fn last_of_presentation(presentation: &Presentation) -> laravel::Result<Option<Value>> {
    let mut about = Review::presentation_id.eq(presentation.id);
    if let Some(published_at) = presentation.published_at {
        // Published after a refusal, for fewer people, it is over.
        about = about & (Review::approved.is_null() | Review::approved.eq(true) | Review::decided_at.gt(published_at));
    }

    last_about(presentation, about, presentation.reviewed_at.is_some()).await
}

/// An approval is left out unless it still counts.
async fn last_about(
    subject: impl Into<Subject>,
    about: Condition,
    is_reviewed: bool,
) -> laravel::Result<Option<Value>> {
    let subject = subject.into();
    // What an earlier owner wrote is not for this one.
    let theirs = subject.reviews() & Review::asked_by.eq(subject.owner_id());
    let last = Review::query()
        .with(Review::group)
        .filter(theirs & about)
        .order_by(Review::created_at.desc())
        .order_by(Review::id.desc())
        .first()
        .await?;
    let Some(review) = last.filter(|review| review.approved != Some(true) || is_reviewed) else {
        return Ok(None);
    };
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
