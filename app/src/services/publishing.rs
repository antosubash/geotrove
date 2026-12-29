//! Publishes maps, stories and dashboards in projects and takes them down. While a group reviews what goes to everyone,
//! nothing here opens one to everyone without its approval.
//!
//! `presentations` says in which order rows are locked.

use laravel::db;
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde_json::Value;

use super::presentations::note_versions;
use super::reviews::{self, Wanted};
use crate::models::{Presentation, Project, ProjectAccess, User};
use crate::policies::Visitor;

/// Shows the draft to whoever sees the project, instead of what was published before. While a group reviews what goes to
/// everyone, that needs `send` in a public project.
pub async fn publish(visitor: &Visitor, id: Uuid, project_id: Uuid, revision: i32) -> laravel::Result<()> {
    publish_as(visitor, id, project_id, revision, Approval::Missing).await?;

    Ok(())
}

/// Asks the reviewers to publish the draft, or publishes it at once if nobody has to look at it. Returns whether it is
/// published.
pub async fn send(
    visitor: &Visitor,
    id: Uuid,
    project_id: Uuid,
    revision: i32,
    note: Option<&str>,
) -> laravel::Result<bool> {
    publish_as(visitor, id, project_id, revision, Approval::Asked(note)).await
}

/// What `publish` does once someone has approved the draft. `parts` holds the ids of those that this person saw.
pub async fn publish_reviewed(
    author: &Visitor,
    id: Uuid,
    project_id: Uuid,
    revision: i32,
    parts: Value,
) -> laravel::Result<()> {
    publish_as(author, id, project_id, revision, Approval::Given(parts)).await?;

    Ok(())
}

/// Whether someone else has looked at what everyone gets.
enum Approval<'a> {
    Missing,
    /// The author sends it, with a note.
    Asked(Option<&'a str>),
    Given(Value),
}

async fn publish_as(
    visitor: &Visitor,
    id: Uuid,
    project_id: Uuid,
    revision: i32,
    approval: Approval<'_>,
) -> laravel::Result<bool> {
    db::transaction(async |_| {
        // Whoever deletes the project or changes it waits, or has done so before the next question.
        let held = Project::query().filter(Project::id.eq(project_id)).lock_for_update();
        held.first().await?;
        if let (Approval::Asked(_), Some(author)) = (&approval, visitor.account()) {
            // Before the presentation, as when they close their account. Naming them in the review needs this lock too.
            let account = User::query().filter(User::id.eq(author.id)).shared_lock();
            account.first().await?;
        }
        let mut presentation = Presentation::locked_or_404(id, Presentation::written_by(visitor)).await?;
        let theirs = Project::id.eq(project_id) & Project::contributed_by(visitor);
        let Some(project) = Project::query().filter(theirs).first().await? else {
            // The same for a project that is hidden from them.
            invalid!(project => lang::get!("There is no project with this id that you can publish in."));
        };
        if presentation.revision != revision {
            invalid!(revision => lang::get!("The draft has changed in the meantime. Look at it again before you publish it."));
        }

        let is_public = project.access == ProjectAccess::Public;
        let reviewers = reviews::reviewers().await?;
        let approved = match (&approval, &reviewers) {
            (Approval::Given(parts), _) if is_public => Some(parts.clone()),
            (Approval::Given(_), _) => {
                invalid!(project => lang::get!("The project is not open to everyone any more."))
            }
            (Approval::Missing, Some(reviewers)) if is_public => invalid!(review => reviews::needed(reviewers)),
            (Approval::Asked(note), Some(_)) if is_public => {
                let author = visitor.account().ok_or_else(|| laravel::abort(404))?;
                let wanted = Wanted::Publish { project_id, revision };
                reviews::send(author, &presentation, &wanted, *note).await?;
                return Ok(false);
            }
            _ => None,
        };
        update!(presentation {
            project_id: project_id,
            published: presentation.draft.clone(),
            published_at: laravel::now(),
            // While a group reviews, only its approval says so.
            for_everyone: approved.is_some() || reviewers.is_none(),
            reviewed_at: approved.as_ref().map(|_| Timestamp::from(laravel::now())),
            reviewed_parts: approved,
        })
        .await?;
        // It may have been sent while someone had to look at it, or for another project.
        reviews::end_for_presentation(id).await?;
        note_versions(&presentation).await?;

        Ok(true)
    })
    .await
}

/// Ends the publishing, and keeps the draft. The caller holds the presentation.
async fn end(presentation: &mut Presentation) -> laravel::Result<()> {
    update!(presentation {
        project_id: None::<Uuid>,
        published: None::<Value>,
        published_at: None::<Timestamp>,
        for_everyone: false,
        reviewed_at: None::<Timestamp>,
        reviewed_parts: None::<Value>,
    })
    .await?;

    note_versions(presentation).await
}

/// Ends the publishing for its author or for the owner of the project.
pub async fn take_down(visitor: &Visitor, id: Uuid) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut presentation = Presentation::locked_or_404(id, Presentation::taken_down_by(visitor)).await?;
        // Or an approval would put it back. What its author wants in another project does not concern this owner.
        let is_author = visitor
            .account()
            .is_some_and(|person| person.id == presentation.author_id);
        if is_author || reviews::is_for_project(id, presentation.project_id).await? {
            reviews::end_for_presentation(id).await?;
        }
        end(&mut presentation).await
    })
    .await
}

/// Takes down all that is published in a project which is being deleted. The caller holds the project, so nobody
/// publishes there any more.
pub async fn end_in_project(project_id: Uuid) -> laravel::Result<()> {
    let there = Presentation::query()
        .filter(Presentation::project_id.eq(project_id))
        .order_by(Presentation::id.asc())
        .lock_for_update();
    for mut presentation in there.get().await? {
        end(&mut presentation).await?;
    }

    Ok(())
}

/// Closes to everyone what nobody has approved, when a project becomes public while a group reviews what everyone gets.
/// The caller holds the project.
pub async fn hold_back_unreviewed(project: &Project, access: ProjectAccess) -> laravel::Result<()> {
    let opens = access == ProjectAccess::Public && project.access != ProjectAccess::Public;
    if opens && reviews::reviewers().await?.is_some() {
        let there = Presentation::project_id.eq(project.id)
            & Presentation::for_everyone.eq(true)
            & Presentation::reviewed_at.is_null();
        let held = Presentation::query().filter(there).order_by(Presentation::id.asc());
        let ids = held.lock_for_update().get().await?.into_iter().map(|found| found.id);
        update!(Presentation::query().filter(Presentation::id.is_in(ids.collect::<Vec<_>>())) {
            for_everyone: false
        })
        .await?;
    }

    Ok(())
}

/// Whether its project is open to everyone, and it is not, because nobody has approved it.
pub async fn waits_for_everyone(presentation: &Presentation) -> laravel::Result<bool> {
    let held_back = Presentation::id.eq(presentation.id)
        & Presentation::for_everyone.eq(false)
        & Presentation::project.exists_where(Project::access.eq(ProjectAccess::Public));

    Presentation::query().filter(held_back).exists().await
}
