//! The only place that decides who may find, see, edit or manage a dataset.
//!
//! Each reason to have a right is one `by_…` function. The conditions `visible_to`, `edited_by` and
//! `managed_by` join the reasons with "or", and narrow the result for AI assistants. `filled_by` adds the
//! uploads that an assistant may make, and `found_by` the datasets whose details everyone may read. Lists, pages,
//! tiles, downloads and the policy all use these conditions, so they cannot disagree.

use laravel::auth::{Access, Auth, policy};
use laravel::db::Condition;
use laravel::lang;
use laravel::model::Relation;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::{Through, Visitor};
use crate::models::{
    AdminOpening, AgreedAccess, Attachment, Dataset, DatasetKind, DatasetVersion, Grant, GrantRole, Group, Image,
    ImageReport, ImageState, Invitation, Kind, Project, ProjectAccess, ProjectMember, Review, Role, Status, User,
};
use crate::services::collections::OPEN_LICENCES;

/// For a dataset that is loaded already. To load one, use `visible_or_404` and the like.
pub struct DatasetPolicy;

#[policy]
impl DatasetPolicy {
    pub async fn find(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Access> {
        allows(dataset, Dataset::found_by(visitor)).await
    }

    pub async fn view(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Access> {
        allows(dataset, Dataset::visible_to(visitor)).await
    }

    pub async fn edit(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Access> {
        allows(dataset, Dataset::edited_by(visitor)).await
    }

    pub async fn manage(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Access> {
        allows(dataset, Dataset::managed_by(visitor)).await
    }
}

async fn allows(dataset: &Dataset, condition: Condition) -> laravel::Result<Access> {
    let allowed = Dataset::query()
        .filter(Dataset::id.eq(dataset.id) & condition)
        .exists()
        .await?;

    Ok(if allowed {
        Access::allow()
    } else {
        Access::deny_as_not_found()
    })
}

fn nothing() -> Condition {
    Dataset::id.is_in(Vec::<Uuid>::new())
}

fn no_image() -> Condition {
    Image::id.is_in(Vec::<Uuid>::new())
}

fn no_project() -> Condition {
    Project::id.is_in(Vec::<Uuid>::new())
}

/// The visitor owns the dataset.
fn by_ownership(visitor: &Visitor) -> Condition {
    match visitor.account() {
        Some(user) => Dataset::owner_id.eq(user.id),
        None => nothing(),
    }
}

/// It is no collection of photos. An administrator could see people in photos that nobody has checked yet, and an
/// assistant sends no archive to a collection that others see.
fn holds_data() -> Condition {
    Dataset::kind.eq(DatasetKind::Data)
}

/// The grant names the person or a group of theirs, and the end date has not passed.
fn active_grant(user: &User) -> Condition {
    let theirs = Grant::user_id.eq(user.id) | Grant::group.exists_where(Group::with_member(user));

    theirs & Grant::active()
}

/// The dataset is shared with the visitor or a group of theirs.
fn by_grant(visitor: &Visitor) -> Condition {
    match visitor.account() {
        Some(user) => Dataset::grants.exists_where(active_grant(user)),
        None => nothing(),
    }
}

/// The dataset is shared with the visitor or a group of theirs as an editor.
fn by_editor_grant(visitor: &Visitor) -> Condition {
    match visitor.account() {
        Some(user) => Dataset::grants.exists_where(active_grant(user) & Grant::role.eq(GrantRole::Editor)),
        None => nothing(),
    }
}

fn active_member(user: &User) -> Condition {
    let theirs = ProjectMember::user_id.eq(user.id) | ProjectMember::group.exists_where(Group::with_member(user));

    theirs & ProjectMember::active()
}

/// The person or a group of theirs is a member of the project, and the end date has not passed.
fn by_membership(user: &User) -> Condition {
    Project::members.exists_where(active_member(user))
}

/// The dataset is in a project of the visitor, and both its owner and the project open it at least to the members.
fn by_project(visitor: &Visitor) -> Condition {
    match visitor.account() {
        Some(user) => {
            let belongs = Project::owner_id.eq(user.id) | by_membership(user);

            agreed_to_anything() & Dataset::project.exists_where(Project::access.ne(ProjectAccess::Private) & belongs)
        }
        None => nothing(),
    }
}

/// The owner agreed to one of these levels, which must include `Public`, or the day has come on which they wanted the
/// dataset to be public. No job runs then: each request compares the date with the clock.
fn agreed_to<const N: usize>(levels: [AgreedAccess; N]) -> Condition {
    // Comparing with an empty column gives neither true nor false, and its opposite would then match nothing.
    let agreed = Dataset::agreed_access.is_not_null() & Dataset::agreed_access.is_in(levels);
    let has_day_come = Dataset::public_from.is_not_null() & Dataset::public_from.le(laravel::now());

    agreed | has_day_come
}

fn agreed_to_anything() -> Condition {
    agreed_to([AgreedAccess::Shared, AgreedAccess::Internal, AgreedAccess::Public])
}

/// The owner agreed to one of these levels, and the project of the dataset, if it has one, allows one of its own.
fn opened_to<const A: usize, const P: usize>(agreed: [AgreedAccess; A], allowed: [ProjectAccess; P]) -> Condition {
    agreed_to(agreed) & (Dataset::project_id.is_null() | Dataset::project.exists_where(Project::access.is_in(allowed)))
}

/// The dataset is open to everyone, also without an account.
fn by_level() -> Condition {
    opened_to([AgreedAccess::Public], [ProjectAccess::Public])
}

/// Its owner lets everyone find the dataset, and its project, if it has one, is public. It opens nothing. Assistants are
/// not narrowed either: everyone can read those details.
fn by_offer() -> Condition {
    Dataset::on_request.eq(true)
        & (Dataset::project_id.is_null() | Dataset::project.exists_where(Project::access.eq(ProjectAccess::Public)))
}

/// The dataset is open to all staff, whoever they are.
fn open_to_staff() -> Condition {
    opened_to(
        [AgreedAccess::Internal, AgreedAccess::Public],
        [ProjectAccess::Internal, ProjectAccess::Public],
    )
}

/// The dataset is open to all staff, and the visitor is one of them.
fn by_staff(visitor: &Visitor) -> Condition {
    if visitor.is_staff() { open_to_staff() } else { nothing() }
}

/// The visitor is an administrator who has given a reason in the last hour. Never through a token: nobody would see
/// who reads along.
fn by_opening(visitor: &Visitor) -> Condition {
    match (visitor.account(), visitor.through()) {
        (Some(user), Through::Browser) if user.is_admin => {
            holds_data() & Dataset::openings.exists_where(active_opening(user))
        }
        _ => nothing(),
    }
}

fn active_opening(user: &User) -> Condition {
    AdminOpening::user_id.eq(user.id) & AdminOpening::active()
}

/// The dataset waits for a review by a group of the visitor, who neither owns nor edits it.
fn by_review(visitor: &Visitor) -> Condition {
    let theirs = by_ownership(visitor) | by_editor_grant(visitor);

    Dataset::reviews.exists_where(Review::sent_to(visitor)) & !theirs
}

/// The company behind an AI assistant or an AI provider may learn of the dataset: its owner allows that, or everyone can
/// read it anyway.
fn open_to_companies() -> Condition {
    Dataset::open_to_assistants.eq(true) | by_level()
}

/// What an assistant reads goes to the company that runs it, so the owner has to allow that, unless everyone can read
/// it anyway.
fn if_open_to(visitor: &Visitor, reasons: Condition) -> Condition {
    match visitor.through() {
        Through::Browser | Through::Script(_) => reasons,
        Through::Assistant(_) => reasons & open_to_companies(),
    }
}

/// Nobody but the owner can open the dataset or read its details, also no reviewer, or could by accepting an
/// invitation, or once someone else changes its project, or on the day that it becomes public. An administrator with an
/// opening does not count: it must not stop the owner's work.
fn only_for_its_owner() -> Condition {
    !(Dataset::grants.exists_where(Grant::active()) | Dataset::invitations.exists_where(Invitation::open()))
        & Dataset::agreed_access.is_null()
        & Dataset::public_from.is_null()
        & Dataset::on_request.eq(false)
        & !Dataset::reviews.exists_where(Review::waiting())
}

/// The visitor is the assistant that created the dataset. It may finish the upload although the
/// owner has not let assistants read the dataset yet.
fn by_creation(visitor: &Visitor) -> Condition {
    match visitor.through() {
        Through::Assistant(token) => by_ownership(visitor) & Dataset::created_through.eq(token) & only_for_its_owner(),
        Through::Browser | Through::Script(_) => nothing(),
    }
}

/// The visitor is an assistant of the owner. Others may see the dataset, but not a file that waits for its release, as
/// each file from an assistant then does. Only an editor would see it at once, so there must be none.
fn by_waiting_upload(visitor: &Visitor) -> Condition {
    let edits = Grant::active() & Grant::role.eq(GrantRole::Editor);
    let will_edit = Invitation::open() & Invitation::role.eq(GrantRole::Editor);

    Dataset::proposed_by(visitor)
        & holds_data()
        & !(Dataset::grants.exists_where(edits) | Dataset::invitations.exists_where(will_edit))
}

/// The dataset is in a project that is open to its members, and its owner agreed to that.
fn open_to_members() -> Condition {
    agreed_to_anything() & Dataset::project.exists_where(Project::access.ne(ProjectAccess::Private))
}

/// Who gets to see a dataset apart from its owner and the people that they share it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SeenBy {
    Nobody,
    /// The members and the owner of its project.
    Members,
    /// All staff.
    Staff,
    /// All staff, and those of its project.
    StaffAndMembers,
    Everyone,
}

/// Since when everyone can find a dataset that they may not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Offered {
    Now,
    /// Its project is not public yet.
    OnceProjectIsPublic,
}

impl Dataset {
    /// The datasets whose details this visitor may read. For the catalog and the page of a dataset, and for nothing else:
    /// whoever may only find one gets nothing of its files, and does not learn where it lies.
    pub fn found_by(visitor: &Visitor) -> Condition {
        Self::visible_to(visitor) | by_offer()
    }

    /// The datasets that this visitor looks at before everyone gets them.
    pub fn reviewed_by(visitor: &Visitor) -> Condition {
        by_review(visitor)
    }

    /// The datasets of which this visitor also gets withdrawn versions. A reviewer does, because the owner can make one
    /// available again later without asking.
    pub fn read_in_full_by(visitor: &Visitor) -> Condition {
        Self::edited_by(visitor) | by_review(visitor)
    }

    /// Its owner agreed that everyone may see or find it, now or on a day, whatever its project allows. The same as
    /// `is_meant_for_everyone`.
    pub fn meant_for_everyone() -> Condition {
        let is_public = Dataset::agreed_access.is_not_null() & Dataset::agreed_access.eq(AgreedAccess::Public);

        is_public | Dataset::public_from.is_not_null() | Dataset::on_request.eq(true)
    }

    /// The datasets that people can ask for at this moment: everyone finds them, and not everyone may open them.
    pub fn on_offer() -> Condition {
        by_offer() & !by_level()
    }

    /// The datasets this visitor may open.
    pub fn visible_to(visitor: &Visitor) -> Condition {
        if_open_to(
            visitor,
            by_ownership(visitor)
                | by_grant(visitor)
                | by_project(visitor)
                | by_staff(visitor)
                | by_level()
                | by_opening(visitor)
                | by_review(visitor),
        )
    }

    /// The datasets whose details and files this visitor may change.
    pub fn edited_by(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser | Through::Script(_) => by_ownership(visitor) | by_editor_grant(visitor),
            // Text in one dataset could trick an assistant into copying private data to another that
            // more people see. The owner makes such a change in the browser.
            Through::Assistant(_) => if_open_to(visitor, by_ownership(visitor)) & only_for_its_owner(),
        }
    }

    /// The datasets this visitor may upload files to. That does not mean that they may see them.
    pub fn filled_by(visitor: &Visitor) -> Condition {
        Self::edited_by(visitor) | by_creation(visitor) | by_waiting_upload(visitor)
    }

    /// The datasets this visitor may propose changes to. Their owner decides about each one. A browser and a script
    /// make their changes themselves.
    pub fn proposed_by(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser | Through::Script(_) => nothing(),
            Through::Assistant(_) => if_open_to(visitor, by_ownership(visitor)),
        }
    }

    /// The datasets this visitor may share, withdraw and delete.
    pub fn managed_by(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser | Through::Script(_) => by_ownership(visitor),
            // Who gets access is for a person to decide.
            Through::Assistant(_) => nothing(),
        }
    }

    /// Whether someone besides the owner can open the dataset or read its details, or could by accepting an invitation.
    pub async fn is_open_to_others(&self) -> laravel::Result<bool> {
        Self::query()
            .filter(Dataset::id.eq(self.id) & !only_for_its_owner())
            .exists()
            .await
    }

    /// Whether an AI provider outside the institute may get what `DatasetVersion::known_to_assistants` gives.
    pub async fn may_leave_the_institute(&self) -> laravel::Result<bool> {
        Self::query()
            .filter(Dataset::id.eq(self.id) & open_to_companies())
            .exists()
            .await
    }

    /// The datasets that this administrator may open by giving a reason.
    pub fn openable_by(admin: &User) -> Condition {
        holds_data() & Dataset::owner_id.ne(admin.id)
    }

    /// When the hour of an administrator ends, if the visitor is one who has opened this dataset.
    pub async fn opened_until(&self, visitor: &Visitor) -> laravel::Result<Option<Timestamp>> {
        let Some(user) = visitor.account().filter(|user| user.is_admin) else {
            return Ok(None);
        };

        AdminOpening::query()
            .filter(AdminOpening::dataset_id.eq(self.id) & active_opening(user))
            .max(AdminOpening::expires_at)
            .await
    }

    /// The datasets that the members of a group can open through it at this moment. For the record of who joins it.
    pub fn reached_by(group: &Group) -> Condition {
        let to_review = Review::waiting() & Review::group_id.eq(group.id);

        Self::shared_with(group) | Dataset::reviews.exists_where(to_review)
    }

    /// The same without those that the group only reviews, which not everyone in it does.
    pub fn shared_with(group: &Group) -> Condition {
        let shared = Dataset::grants.exists_where(Grant::group_id.eq(group.id) & Grant::active());
        let member = ProjectMember::group_id.eq(group.id) & ProjectMember::active();
        let in_project = Dataset::project.exists_where(Project::members.exists_where(member));

        shared | open_to_members() & in_project
    }

    /// The visitor's own list: what they own, and what is shared with them, also through a project. `visible_to`
    /// keeps out what they could not open.
    pub fn own_or_shared_with(visitor: &Visitor) -> Condition {
        (by_ownership(visitor) | by_grant(visitor) | by_project(visitor)) & Self::visible_to(visitor)
    }

    /// Whether everyone finds it, or will. For its owner.
    pub async fn offered(&self) -> laravel::Result<Option<Offered>> {
        if !self.is_on_request() {
            return Ok(None);
        }
        let is_found = Self::query()
            .filter(Dataset::id.eq(self.id) & by_offer())
            .exists()
            .await?;

        Ok(Some(if is_found {
            Offered::Now
        } else {
            Offered::OnceProjectIsPublic
        }))
    }

    /// For the page of a dataset alone. Check `DatasetPolicy::view` before anything of its files is shown.
    pub async fn found_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::found_by(visitor)).await
    }

    /// For the page of its owner. It leaves out people without a verified account, who are never members.
    pub async fn seen_by(&self) -> laravel::Result<SeenBy> {
        for (condition, seen_by) in [
            (by_level(), SeenBy::Everyone),
            (open_to_staff() & open_to_members(), SeenBy::StaffAndMembers),
            (open_to_staff(), SeenBy::Staff),
            (open_to_members(), SeenBy::Members),
        ] {
            if Self::query()
                .filter(Dataset::id.eq(self.id) & condition)
                .exists()
                .await?
            {
                return Ok(seen_by);
            }
        }

        Ok(SeenBy::Nobody)
    }

    pub async fn visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::seen_or_404(&Visitor::of(auth).await?, id).await
    }

    /// `visible_or_404` for a visitor who is known already, such as an assistant at `/mcp`.
    pub async fn seen_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::visible_to(visitor)).await
    }

    /// Whoever may decide about a report on one of its photos: those who check them, and administrators.
    pub fn judged_by(visitor: &Visitor) -> Condition {
        Self::edited_by(visitor) | Dataset::reports.exists_where(ImageReport::overseen_by(visitor))
    }

    pub async fn editable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::edited_by(&Visitor::of(auth).await?)).await
    }

    pub async fn fillable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::filled_or_404(&Visitor::of(auth).await?, id).await
    }

    /// `fillable_or_404` for a visitor who is known already.
    pub async fn filled_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::filled_by(visitor)).await
    }

    /// For the tools at `/mcp`.
    pub async fn proposable_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::proposed_by(visitor)).await
    }

    pub async fn managed_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::managed_by(&Visitor::of(auth).await?)).await
    }

    /// Holds the dataset until the transaction ends, and then checks the condition. Whoever deletes the
    /// dataset or gives it to someone new waits until then. In one query, the check could still miss a new grant.
    pub async fn locked_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        let held = Self::query().filter(Dataset::id.eq(id)).lock_for_update();
        held.first().await?.ok_or_else(|| laravel::abort(404))?;

        Self::matching_or_404(id, condition).await
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        match Self::query().filter(Dataset::id.eq(id) & condition).first().await? {
            Some(dataset) => Ok(dataset),
            // Laravel's own answer for a missing record would name the model and the id.
            None => Err(laravel::abort(404)),
        }
    }
}

/// Whoever sees a project may still not see the datasets in it: `Dataset::visible_to` decides about each.
impl Project {
    /// The projects whose page this visitor may open. Assistants get only what everyone can read, because no owner of a
    /// project has allowed them more.
    pub fn visible_to(visitor: &Visitor) -> Condition {
        let public = Project::access.eq(ProjectAccess::Public);

        match visitor.through() {
            Through::Browser | Through::Script(_) => {
                public | Self::open_to_staff(visitor) | Self::belonging_to(visitor)
            }
            Through::Assistant(_) => public,
        }
    }

    /// The project is open to all staff, and the visitor is one of them.
    fn open_to_staff(visitor: &Visitor) -> Condition {
        if visitor.is_staff() {
            Project::access.eq(ProjectAccess::Internal)
        } else {
            no_project()
        }
    }

    /// The projects this visitor may change, delete and choose the members of.
    pub fn managed_by(visitor: &Visitor) -> Condition {
        match (visitor.account(), visitor.through()) {
            (Some(user), Through::Browser | Through::Script(_)) => Project::owner_id.eq(user.id),
            _ => no_project(),
        }
    }

    /// The projects this visitor may put their own datasets into: their own, and those where they contribute. A private
    /// project is closed to its contributors too.
    pub fn contributed_by(visitor: &Visitor) -> Condition {
        let contributes = match (visitor.account(), visitor.through()) {
            (Some(user), Through::Browser | Through::Script(_)) => {
                Project::members.exists_where(active_member(user) & ProjectMember::role.eq(Role::Contributor))
                    & Project::access.ne(ProjectAccess::Private)
            }
            _ => no_project(),
        };

        Self::managed_by(visitor) | contributes
    }

    /// The visitor's own list: what they own, and what they are a member of. A private project is its owner's alone.
    pub fn belonging_to(visitor: &Visitor) -> Condition {
        match visitor.account() {
            Some(user) => {
                Self::managed_by(visitor) | (Project::access.ne(ProjectAccess::Private) & by_membership(user))
            }
            None => Self::managed_by(visitor),
        }
    }

    pub async fn visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::visible_to(&Visitor::of(auth).await?)).await
    }

    pub async fn managed_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::managed_by(&Visitor::of(auth).await?)).await
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        match Self::query().filter(Project::id.eq(id) & condition).first().await? {
            Some(project) => Ok(project),
            None => Err(laravel::abort(404)),
        }
    }
}

impl DatasetVersion {
    /// The versions this visitor may open. Until one is released, only those who may edit it learn that it exists, and
    /// those who review its release.
    pub fn visible_to(visitor: &Visitor) -> Condition {
        DatasetVersion::dataset.exists_where(Dataset::visible_to(visitor))
            & (Self::shown()
                | DatasetVersion::dataset.exists_where(Dataset::edited_by(visitor))
                | Self::by_review(visitor))
    }

    /// Its release waits for a review by this visitor.
    fn by_review(visitor: &Visitor) -> Condition {
        let to_release = DatasetVersion::reviews.exists_where(Review::sent_to(visitor));

        to_release & DatasetVersion::dataset.exists_where(by_review(visitor))
    }

    /// The released versions, which pages and lists pick the newest of. It may be withdrawn: an older one does not take its
    /// place, because it may have the same fault.
    pub fn shown() -> Condition {
        DatasetVersion::status.eq(Status::Ready) & DatasetVersion::released_at.is_not_null()
    }

    /// The version whose facts go into a draft by AI: the newest that an assistant of the dataset's owner could open if
    /// the dataset is open to assistants. One that waits for its release says nothing while others can open the dataset,
    /// because the draft is for them. An archive of photos has no such facts.
    pub async fn known_to_assistants(dataset: &Dataset) -> laravel::Result<Option<Self>> {
        let only_its_owner = Dataset::query()
            .filter(Dataset::id.eq(dataset.id) & only_for_its_owner())
            .exists()
            .await?;
        let newest = if only_its_owner {
            Self::query()
                .filter(DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::status.eq(Status::Ready))
                .order_by(DatasetVersion::number.desc())
                .first()
                .await?
        } else {
            Self::newest_offered(dataset.id).await?
        };

        Ok(newest.filter(|version| version.kind != Kind::Images))
    }

    pub async fn visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::visible_to(&Visitor::of(auth).await?)).await
    }

    pub async fn editable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let editable = Dataset::edited_by(&Visitor::of(auth).await?);
        Self::matching_or_404(id, DatasetVersion::dataset.exists_where(editable)).await
    }

    /// For the tools at `/mcp`: any version of a dataset that the visitor may propose changes to, also one that they may
    /// not see. An answer may say no more about that one than why it cannot be released.
    pub async fn proposable_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        let proposable = Dataset::proposed_by(visitor);
        Self::matching_or_404(id, DatasetVersion::dataset.exists_where(proposable)).await
    }

    /// For the upload and its status. Whoever gets a version here may not be allowed to see it.
    pub async fn fillable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let fillable = Dataset::filled_by(&Visitor::of(auth).await?);
        Self::matching_or_404(id, DatasetVersion::dataset.exists_where(fillable)).await
    }

    pub async fn managed_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let managed = Dataset::managed_by(&Visitor::of(auth).await?);
        Self::matching_or_404(id, DatasetVersion::dataset.exists_where(managed)).await
    }

    /// For tiles and downloads: a visible version whose files can be sent.
    pub async fn served_or_refused(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::served_to(&Visitor::of(auth).await?, id).await
    }

    /// Checks again while a long answer is being sent, with the visitor as they are now.
    pub async fn still_served(visitor: &Visitor, id: Uuid) -> laravel::Result<()> {
        Self::served_to(&visitor.reload().await?, id).await?;

        Ok(())
    }

    /// `served_or_refused` for a visitor who is known already.
    ///
    /// Access comes first, so that every other answer is only for people who may see the dataset.
    pub async fn served_to(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        // An archive of photos holds every original, so it is never sent, also not to its owner.
        let served = DatasetVersion::kind.ne(Kind::Images);
        let version = Self::matching_or_404(id, Self::visible_to(visitor) & served).await?;
        if version.status != Status::Ready {
            return Err(laravel::abort_with(409, lang::get!("This dataset is not ready yet.")));
        }
        if version.withdrawn_at.is_some() {
            let in_full = Dataset::id.eq(version.dataset_id) & Dataset::read_in_full_by(visitor);
            if !Dataset::query().filter(in_full).exists().await? {
                return Err(laravel::abort_with(410, lang::get!("This version has been withdrawn.")));
            }
        }

        Ok(version)
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        match Self::query()
            .filter(DatasetVersion::id.eq(id) & condition)
            .first()
            .await?
        {
            Some(version) => Ok(version),
            None => Err(laravel::abort(404)),
        }
    }
}

impl Image {
    /// The photos this visitor may open. Assistants get none.
    pub fn visible_to(visitor: &Visitor) -> Condition {
        // An opening by an administrator is no reason: it holds for no collection.
        let by_name = by_grant(visitor) | by_project(visitor) | by_staff(visitor) | by_review(visitor);

        match visitor.through() {
            Through::Browser | Through::Script(_) => {
                Self::checked_by(visitor)
                    | (Self::open_to_named() & Image::dataset.exists_where(by_name))
                    | (Self::open_to_everyone() & Image::dataset.exists_where(by_level()))
            }
            Through::Assistant(_) => no_image(),
        }
    }

    /// The photos that a map, a story or a dashboard can show to this visitor: those that they may open and that
    /// nothing hides from others. So one that is withheld, reported or not checked again is gone for its owner too.
    pub fn presented_to(visitor: &Visitor) -> Condition {
        Self::visible_to(visitor) & Self::open_to_named()
    }

    /// The photos that this visitor gets once nothing hides them for a while: a missing check, a report or a
    /// withdrawal. For what is stored on their behalf, and never for what is sent.
    pub fn kept_for(visitor: &Visitor) -> Condition {
        let by_name = by_grant(visitor) | by_project(visitor) | by_staff(visitor) | by_review(visitor);

        match visitor.through() {
            Through::Browser | Through::Script(_) => {
                Image::dataset.exists_where(Dataset::edited_by(visitor) | by_name)
                    | (Self::has_open_licence() & Image::dataset.exists_where(by_level()))
            }
            Through::Assistant(_) => no_image(),
        }
    }

    /// The photos this visitor may check, cover, withhold and place. An editor gets only those that a program has
    /// covered. The photos of an archive that is still being stored may disappear again.
    fn checked_by(visitor: &Visitor) -> Condition {
        let is_covered = Image::state.is_in([ImageState::Cleaned, ImageState::Checked]);
        let edited = Image::dataset.exists_where(Dataset::edited_by(visitor));

        match visitor.through() {
            Through::Browser | Through::Script(_) => {
                (Self::managed_by(visitor) | (edited & is_covered))
                    & Image::version.exists_where(DatasetVersion::shown())
            }
            Through::Assistant(_) => no_image(),
        }
    }

    /// The photos that still wait to be covered, for those who will check them. Only their number is for an editor.
    pub fn waiting_for(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser | Through::Script(_) => {
                Image::state.eq(ImageState::Waiting)
                    & Image::dataset.exists_where(Dataset::edited_by(visitor))
                    & Image::version.exists_where(DatasetVersion::shown())
            }
            Through::Assistant(_) => no_image(),
        }
    }

    fn managed_by(visitor: &Visitor) -> Condition {
        Image::dataset.exists_where(Dataset::managed_by(visitor))
    }

    /// What the people get that a collection is opened to by name, as a member or as staff: each covered photo that
    /// someone has checked and nobody withholds.
    pub fn open_to_named() -> Condition {
        Image::state.eq(ImageState::Checked) & Self::opens_once_checked()
    }

    /// Nothing but a missing check keeps these photos from others.
    pub fn opens_once_checked() -> Condition {
        let is_served = DatasetVersion::shown() & DatasetVersion::withdrawn_at.is_null();

        Image::withheld_at.is_null() & !Self::is_hidden_by_report() & Image::version.exists_where(is_served)
    }

    /// Someone has reported something that others must not see, and nobody has decided about it yet.
    pub fn is_hidden_by_report() -> Condition {
        Image::reports.exists_where(ImageReport::hides.eq(true) & ImageReport::decision.is_null())
    }

    /// What everyone else gets of a public collection: those of them whose licence lets others use them.
    pub fn open_to_everyone() -> Condition {
        Self::open_to_named() & Self::has_open_licence()
    }

    pub fn has_open_licence() -> Condition {
        Image::licence.is_in(OPEN_LICENCES)
    }

    pub async fn visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::seen_or_404(&Visitor::of(auth).await?, id).await
    }

    /// `visible_or_404` for a visitor who is known already.
    pub async fn seen_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::visible_to(visitor)).await
    }

    /// For the decisions about a photo that an editor may take too.
    pub async fn checkable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::checked_by(&Visitor::of(auth).await?)).await
    }

    /// For the original, and for deleting.
    pub async fn managed_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let visitor = Visitor::of(auth).await?;
        Self::matching_or_404(id, Self::managed_by(&visitor) & Self::visible_to(&visitor)).await
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        match Self::query().filter(Image::id.eq(id) & condition).first().await? {
            Some(image) => Ok(image),
            None => Err(laravel::abort(404)),
        }
    }
}

impl ImageReport {
    /// The reports that this visitor decides about: those of the collections that they check. An assistant decides nothing.
    pub fn checked_by(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser | Through::Script(_) => ImageReport::dataset.exists_where(Dataset::edited_by(visitor)),
            Through::Assistant(_) => ImageReport::id.is_in(Vec::<Uuid>::new()),
        }
    }

    /// The reports that an administrator decides about: those that nobody has decided yet, about photos that someone has
    /// checked. Others cannot see the rest anyway. Never through a token, because nobody would see who reads along.
    pub fn overseen_by(visitor: &Visitor) -> Condition {
        let is_shown = Image::state.eq(ImageState::Checked) & Image::version.exists_where(DatasetVersion::shown());

        match (visitor.account(), visitor.through()) {
            (Some(user), Through::Browser) if user.is_admin => {
                ImageReport::decision.is_null() & ImageReport::image.exists_where(is_shown)
            }
            _ => ImageReport::id.is_in(Vec::<Uuid>::new()),
        }
    }

    pub async fn overseen_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let overseen = Self::overseen_by(&Visitor::of(auth).await?);
        let report = Self::query().filter(ImageReport::id.eq(id) & overseen).first();

        report.await?.ok_or_else(|| laravel::abort(404))
    }

    pub async fn decidable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let decidable = Self::checked_by(&Visitor::of(auth).await?);
        let report = Self::query().filter(ImageReport::id.eq(id) & decidable).first();

        report.await?.ok_or_else(|| laravel::abort(404))
    }
}

impl Attachment {
    /// An attachment that can be sent, and its version. Whoever may not see the version learns nothing of its attachments.
    pub async fn served_or_refused(auth: &Auth<User>, id: Uuid) -> laravel::Result<(Self, DatasetVersion)> {
        let attachment = Self::find(id).await?.ok_or_else(|| laravel::abort(404))?;
        let version = DatasetVersion::served_or_refused(auth, attachment.version_id).await?;

        Ok((attachment, version))
    }
}
