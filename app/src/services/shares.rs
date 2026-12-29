//! What the page of a dataset says about who else gets to see it.

use laravel::auth::Authorizable;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{AgreedAccess, Dataset, Grant, Invitation};
use crate::policies::{DatasetPolicy, Offered, SeenBy, Visitor};
use crate::services::{groups, projects};

/// Only the owner learns who else has access. For anyone else, all but the project stays empty.
#[derive(Default)]
pub struct Shares {
    /// Only for those who may open its page.
    pub project: Option<Value>,
    pub grants: Vec<Value>,
    /// The groups that it can be shared with.
    pub groups: Vec<String>,
    pub invitations: Vec<Value>,
    pub seen_by: Option<SeenBy>,
    pub agreed_access: Option<AgreedAccess>,
    pub public_from: Option<Timestamp>,
    pub on_request: Option<Offered>,
}

impl Shares {
    pub async fn of(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Self> {
        let project = match dataset.project_id {
            Some(project_id) => projects::named(visitor, project_id).await?,
            None => None,
        };
        if !visitor.can(DatasetPolicy::manage, dataset).await? {
            return Ok(Self {
                project,
                ..Self::default()
            });
        }

        let invitations = Invitation::query()
            .filter(Invitation::dataset_id.eq(dataset.id) & Invitation::unanswered())
            .order_by(Invitation::email.asc())
            .get()
            .await?;
        let invitations = invitations
            .iter()
            .map(|invitation| {
                json!({
                    "id": invitation.id,
                    "email": invitation.email,
                    "role": invitation.role,
                    "access_until": invitation.access_until,
                    "expires_at": invitation.expires_at,
                })
            })
            .collect();
        let (agreed_access, public_from) = dataset.agreed_now();

        Ok(Self {
            project,
            grants: Grant::listed(dataset.id).await?,
            groups: groups::offered(visitor).await?,
            invitations,
            seen_by: Some(dataset.seen_by().await?),
            agreed_access,
            public_from,
            on_request: dataset.offered().await?,
        })
    }
}
