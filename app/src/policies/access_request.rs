//! Which requests for access wait, and for whom.

use laravel::auth::Auth;
use laravel::db::Condition;
use laravel::model::Relation;
use laravel::str::Uuid;

use super::{Through, Visitor};
use crate::models::{AccessRequest, Dataset, User};

fn nothing() -> Condition {
    AccessRequest::id.is_in(Vec::<Uuid>::new())
}

impl AccessRequest {
    /// It has neither been answered nor ended.
    pub fn unanswered() -> Condition {
        AccessRequest::decision.is_null() & AccessRequest::ended_at.is_null()
    }

    /// An answer can still come. A dataset can become public by itself on a day, so the dataset is looked at too.
    pub fn waiting() -> Condition {
        Self::unanswered() & AccessRequest::dataset.exists_where(Dataset::on_offer())
    }

    /// The requests that this visitor answers: those for their own datasets. Never through a token, because who gets
    /// access is for a person to decide. Those of a disabled account are left out, and come back with it.
    pub fn decided_by(visitor: &Visitor) -> Condition {
        match visitor.through() {
            Through::Browser => {
                let may_have_access = User::disabled_at.is_null() & User::email_verified_at.is_not_null();

                AccessRequest::dataset.exists_where(Dataset::managed_by(visitor))
                    & (AccessRequest::user_id.is_null() | AccessRequest::user.exists_where(may_have_access))
            }
            Through::Script(_) | Through::Assistant(_) => nothing(),
        }
    }

    /// The requests that this visitor sent.
    pub fn sent_by(visitor: &Visitor) -> Condition {
        match visitor.account() {
            Some(user) => AccessRequest::user_id.eq(user.id),
            None => nothing(),
        }
    }

    pub async fn decidable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::decided_by(&Visitor::of(auth).await?)).await
    }

    pub async fn sent_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::sent_by(&Visitor::of(auth).await?)).await
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        let found = Self::query().filter(AccessRequest::id.eq(id) & condition);

        // Laravel's own answer for a missing record would name the model and the id.
        found.first().await?.ok_or_else(|| laravel::abort(404))
    }
}
