//! What waits for someone to look at it before everyone gets it, and who may do that.

use laravel::auth::Auth;
use laravel::db::Condition;
use laravel::model::Relation;
use laravel::str::Uuid;

use super::{Through, Visitor};
use crate::models::{Dataset, Group, Presentation, Review, User};

impl Review {
    /// Nobody has decided yet.
    pub fn waiting() -> Condition {
        Review::approved.is_null()
    }

    /// The ones that this visitor decides about. `Dataset::reviewed_by` lets them see each dataset until then, and the
    /// page of the review shows them the draft of a presentation.
    pub fn waits_for(visitor: &Visitor) -> Condition {
        let of_datasets = Review::dataset.exists_where(Dataset::reviewed_by(visitor));
        let of_presentations = Review::presentation.exists_where(Presentation::reviewed_by(visitor));

        Self::sent_to(visitor) & (of_datasets | of_presentations)
    }

    /// Those that wait for a group of this visitor. Never for an administrator, who chooses who is in a group, and never
    /// through a token, because nobody would see who reads along.
    pub(super) fn sent_to(visitor: &Visitor) -> Condition {
        match (visitor.account(), visitor.through()) {
            (Some(user), Through::Browser) if !user.is_admin => {
                Self::waiting() & Review::group.exists_where(Group::with_member(user))
            }
            _ => Review::id.is_in(Vec::<Uuid>::new()),
        }
    }

    pub async fn decidable_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        Self::waiting_or_404(&Visitor::of(auth).await?, id).await
    }

    pub async fn waiting_or_404(visitor: &Visitor, id: Uuid) -> laravel::Result<Self> {
        Self::matching_or_404(id, Self::waits_for(visitor)).await
    }

    /// For the owner of the dataset or the author of the presentation, also once someone has decided.
    pub async fn managed_or_404(auth: &Auth<User>, id: Uuid) -> laravel::Result<Self> {
        let visitor = Visitor::of(auth).await?;
        let theirs = Review::dataset.exists_where(Dataset::managed_by(&visitor))
            | Review::presentation.exists_where(Presentation::written_by(&visitor));
        Self::matching_or_404(id, theirs).await
    }

    async fn matching_or_404(id: Uuid, condition: Condition) -> laravel::Result<Self> {
        let found = Self::query().filter(Review::id.eq(id) & condition);

        // Laravel's own answer for a missing record would name the model and the id.
        found.first().await?.ok_or_else(|| laravel::abort(404))
    }
}
