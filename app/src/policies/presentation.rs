//! The only place that decides who may read, change or take down a map, a story or a dashboard. The conditions are built
//! from those of `Project`. Whoever sees a presentation may still not open the datasets in it:
//! `DatasetVersion::visible_to` decides about each, and `presentations::shown_to` leaves out the others.

use laravel::db::Condition;
use laravel::model::Relation;
use laravel::str::Uuid;

use super::{Through, Visitor};
use crate::models::{DatasetVersion, Image, Kind, Presentation, Project, ProjectAccess, Review, Status};

fn nothing() -> Condition {
    Presentation::id.is_in(Vec::<Uuid>::new())
}

/// The visitor made it.
fn by_authorship(visitor: &Visitor) -> Condition {
    match visitor.account() {
        Some(user) => Presentation::author_id.eq(user.id),
        None => nothing(),
    }
}

/// It is published in a project that the visitor owns, or is a member of unless the project is private.
fn by_project(visitor: &Visitor) -> Condition {
    Presentation::project.exists_where(Project::belonging_to(visitor))
}

/// It is published in a project that is open to all staff, and the visitor is one of them.
fn by_staff(visitor: &Visitor) -> Condition {
    if visitor.is_staff() {
        Presentation::project.exists_where(Project::access.is_in([ProjectAccess::Internal, ProjectAccess::Public]))
    } else {
        nothing()
    }
}

/// It is published for everyone, also without an account.
fn by_level() -> Condition {
    Presentation::for_everyone.eq(true) & Presentation::project.exists_where(Project::access.eq(ProjectAccess::Public))
}

/// A reason that counts whether or not it is for everyone. Never for an assistant, which gets what guests get.
fn by_belonging(visitor: &Visitor) -> Condition {
    match visitor.through() {
        Through::Browser | Through::Script(_) => by_authorship(visitor) | by_project(visitor) | by_staff(visitor),
        Through::Assistant(_) => nothing(),
    }
}

impl Presentation {
    /// Those of which this visitor may read what is published. An assistant gets what guests get.
    pub fn visible_to(visitor: &Visitor) -> Condition {
        Presentation::published.is_not_null() & (by_belonging(visitor) | by_level())
    }

    /// Those of which this visitor also gets the parts that the reviewer did not see, as far as they may open them.
    /// Others get it only because someone approved it, and nobody has approved those parts.
    pub fn read_in_full_by(visitor: &Visitor) -> Condition {
        Presentation::published.is_not_null() & by_belonging(visitor)
    }

    /// Those whose draft waits for this visitor to decide whether everyone gets it. They get it through the review, and
    /// only as a guest would.
    pub fn reviewed_by(visitor: &Visitor) -> Condition {
        Presentation::reviews.exists_where(Review::sent_to(visitor)) & !by_authorship(visitor)
    }

    /// Those that this visitor may publish, take down and delete, and whose draft is theirs. Never an assistant: what
    /// others get is for a person to decide.
    pub fn written_by(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser | Through::Script(_) => by_authorship(visitor),
            Through::Assistant(_) => nothing(),
        }
    }

    /// Those whose draft this visitor may read and change. An assistant only gets one that its user lets assistants read,
    /// or that it changed last itself. `drafted_or_404` also checks what is in it.
    fn drafted_by(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser | Through::Script(_) => by_authorship(visitor),
            Through::Assistant(token) => {
                // Comparing with an empty column gives neither true nor false.
                let is_its_own = Presentation::drafted_through.is_not_null() & Presentation::drafted_through.eq(token);
                by_authorship(visitor) & (Presentation::open_to_assistants.eq(true) | is_its_own)
            }
        }
    }

    /// Those whose publishing this visitor may end: their own, and all in a project of theirs.
    pub fn taken_down_by(visitor: &Visitor) -> Condition {
        let theirs = Self::written_by(visitor) | Presentation::project.exists_where(Project::managed_by(visitor));

        Presentation::published.is_not_null() & theirs
    }

    /// For its page, which leads the author to the draft while nothing is published.
    pub async fn visible_or_own_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::visible_to(visitor) | Self::written_by(visitor)).await
    }

    pub async fn writable_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::written_by(visitor)).await
    }

    /// For reading or changing the draft. An assistant gets none that names a dataset which it may not read.
    pub async fn drafted_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        let presentation = Self::matching_or_404(id, Self::drafted_by(visitor)).await?;
        if !presentation.names_only_readable(visitor).await? {
            return Err(laravel::abort(404));
        }

        Ok(presentation)
    }

    /// All those whose draft `drafted_or_404` gives this visitor. For a list, and only of one person's own drafts.
    pub async fn readable_drafts(visitor: &Visitor) -> laravel::Result<Vec<Self>> {
        let mut readable = Vec::new();
        for presentation in Self::query().filter(Self::drafted_by(visitor)).get().await? {
            if presentation.names_only_readable(visitor).await? {
                readable.push(presentation);
            }
        }

        Ok(readable)
    }

    /// Whether an assistant may read all that the draft names. A person reads their draft whatever it names.
    async fn names_only_readable(&self, visitor: &Visitor) -> laravel::Result<bool> {
        let Through::Assistant(_) = visitor.through() else {
            return Ok(true);
        };
        let content = self.draft_content()?;
        let versions: Vec<Uuid> = content.versions().into_iter().collect();
        let photos: Vec<Uuid> = content.images().into_iter().collect();
        if versions.is_empty() && photos.is_empty() {
            return Ok(true);
        }
        let (version_count, photo_count) = (versions.len() as u64, photos.len() as u64);
        let readable = DatasetVersion::id.is_in(versions) & DatasetVersion::visible_to(visitor);
        let seen = Image::id.is_in(photos) & Image::visible_to(visitor);

        Ok(DatasetVersion::query().filter(readable).count().await? == version_count
            && Image::query().filter(seen).count().await? == photo_count)
    }

    /// Holds the presentation until the transaction ends. The caller then checks the right again, in a query of its own:
    /// in one query, the check could still miss what has changed meanwhile.
    pub async fn hold(id: Uuid) -> laravel::Result<()> {
        let held = Self::query().filter(Presentation::id.eq(id)).lock_for_update();
        held.first().await?.ok_or_else(|| laravel::abort(404))?;

        Ok(())
    }

    /// Holds the presentation until the transaction ends, and then checks the condition.
    pub async fn locked_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        Self::hold(id).await?;

        Self::matching_or_404(id, condition).await
    }

    pub async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        let found = Self::query().filter(Presentation::id.eq(id) & condition);

        // Laravel's own answer for a missing record would name the model and the id.
        found.first().await?.ok_or_else(|| laravel::abort(404))
    }
}

impl DatasetVersion {
    /// The versions that a presentation can show to this visitor. A withdrawn one is shown to nobody, also not to its
    /// owner, so that the page looks the same to them as to others.
    pub fn presented_to(visitor: &Visitor) -> Condition {
        Self::usable_by(visitor) & DatasetVersion::withdrawn_at.is_null()
    }

    /// The versions that this visitor may put into a presentation.
    pub fn usable_by(visitor: &Visitor) -> Condition {
        Self::visible_to(visitor) & DatasetVersion::status.eq(Status::Ready) & DatasetVersion::kind.ne(Kind::Images)
    }
}
