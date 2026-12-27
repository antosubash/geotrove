//! The only place that decides who may see or manage a dataset.
//!
//! Lists, pages and the policy all use the two conditions below, so they cannot disagree.

use laravel::auth::{Access, Auth, MustVerifyEmail, policy};
use laravel::db::Condition;
use laravel::model::Relation;
use laravel::str::Uuid;

use crate::models::{Attachment, Dataset, DatasetVersion, Grant, User};

pub struct DatasetPolicy;

#[policy]
impl DatasetPolicy {
    pub async fn view(user: Option<&User>, dataset: &Dataset) -> laravel::Result<Access> {
        allows(dataset, Dataset::visible_to(user)).await
    }

    pub async fn manage(user: Option<&User>, dataset: &Dataset) -> laravel::Result<Access> {
        allows(dataset, Dataset::managed_by(user)).await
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

impl Dataset {
    /// The datasets this person owns, and those shared with them whose end date has not passed.
    pub fn visible_to(user: Option<&User>) -> Condition {
        let Some(user) = user.filter(|user| user.has_verified_email()) else {
            return nothing();
        };

        let granted = Grant::user_id.eq(user.id) & (Grant::expires_at.is_null() | Grant::expires_at.gt(laravel::now()));

        Self::managed_by(Some(user)) | Dataset::grants.exists_where(granted)
    }

    /// The datasets this person may change and share.
    pub fn managed_by(user: Option<&User>) -> Condition {
        match user.filter(|user| user.has_verified_email()) {
            Some(user) => Dataset::owner_id.eq(user.id),
            None => nothing(),
        }
    }

    pub async fn visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let user = auth.user().await?;
        Self::matching_or_404(id, Self::visible_to(user.as_ref())).await
    }

    pub async fn managed_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let user = auth.user().await?;
        Self::matching_or_404(id, Self::managed_by(user.as_ref())).await
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        match Self::query().filter(Dataset::id.eq(id) & condition).first().await? {
            Some(dataset) => Ok(dataset),
            // Laravel's own answer for a missing record would name the model and the id.
            None => Err(laravel::abort(404)),
        }
    }
}

impl DatasetVersion {
    pub async fn visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let user = auth.user().await?;
        Self::matching_or_404(id, Dataset::visible_to(user.as_ref())).await
    }

    /// Checks again while a long answer is being sent. `Auth` would still hold the user as loaded at its start.
    pub async fn still_visible_or_404(user_id: u64, id: Uuid) -> laravel::Result<()> {
        let user = User::find(user_id).await?;
        Self::matching_or_404(id, Dataset::visible_to(user.as_ref())).await?;

        Ok(())
    }

    pub async fn managed_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let user = auth.user().await?;
        Self::matching_or_404(id, Dataset::managed_by(user.as_ref())).await
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        let version = Self::query()
            .filter(DatasetVersion::id.eq(id) & DatasetVersion::dataset.exists_where(condition))
            .first()
            .await?;

        match version {
            Some(version) => Ok(version),
            None => Err(laravel::abort(404)),
        }
    }
}

impl Attachment {
    /// The attachment and its version. Whoever may not see the version learns nothing of its attachments.
    pub async fn visible_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<(Self, DatasetVersion)> {
        let attachment = Self::find(id).await?.ok_or_else(|| laravel::abort(404))?;
        let version = DatasetVersion::visible_or_404(auth, attachment.version_id).await?;

        Ok((attachment, version))
    }
}
