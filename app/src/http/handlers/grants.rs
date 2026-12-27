use laravel::auth::{Auth, MustVerifyEmail};
use laravel::db;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::models::{Dataset, DatasetKind, Grant, User};
use crate::services::{deletions, invitations};

#[laravel::input]
#[validate(anyone)]
pub struct NewGrant {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: String,
    /// The moment access ends. A form that asks for a date must send the end of that day where the owner is.
    pub expires_at: Option<Timestamp>,
}

impl NewGrant {
    /// The checked form, for a dataset of `owner`.
    pub async fn from(request: &Request, dataset: &Dataset, owner: &User) -> laravel::Result<Self> {
        let form = request.validate::<Self>().await?;

        if dataset.kind == DatasetKind::Images {
            invalid!(email => "Photo collections cannot be shared yet.");
        }

        if form.expires_at.is_some_and(|end| end <= laravel::now().into()) {
            invalid!(expires_at => "Choose a date in the future.");
        }
        if form.email == owner.email {
            invalid!(email => "You own this dataset, so you already have access.");
        }

        Ok(form)
    }
}

pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let person = give(&dataset, &request).await?;

    Ok(Redirect::back().with("status", format!("{} can now see this dataset.", person.name)))
}

/// Shares a dataset with the person that the form names. The caller has made sure that the visitor may.
pub async fn give(dataset: &Dataset, request: &Request) -> laravel::Result<User> {
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let form = NewGrant::from(request, dataset, &owner).await?;

    let person = User::query().filter(User::email.eq(&form.email)).first().await?;
    // An unconfirmed address answers like an unknown one, so nobody learns who has started to register.
    let Some(person) = person.filter(|person| person.has_verified_email()) else {
        invalid!(
            email => "Nobody has confirmed an account with this address yet.",
            invite => "You can invite them by email.",
        );
    };

    db::transaction(async |_| {
        // An open invitation would later set its own end date.
        invitations::close(dataset.id, &person.email).await?;
        deletions::gone_is_404(Grant::give(dataset.id, person.id, form.expires_at).await)
    })
    .await?;

    Ok(person)
}

pub async fn destroy(auth: Auth<User>, Params((id, grant)): Params<(Uuid, i64)>) -> laravel::Result<Redirect> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    take_back(&dataset, grant).await?;

    Ok(Redirect::back().with("status", "Access removed."))
}

/// Ends a person's access. The caller has made sure that the visitor may.
pub async fn take_back(dataset: &Dataset, grant: i64) -> laravel::Result<()> {
    // The database counts up to what fits an i64, so take one and refuse the rest as not found.
    let grant = u64::try_from(grant).map_err(|_| laravel::abort(404))?;
    let grant = Grant::query()
        .with(Grant::user)
        .filter(Grant::id.eq(grant) & Grant::dataset_id.eq(dataset.id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    db::transaction(async |_| {
        // An open invitation would let them back in. It goes first, because someone who accepts it
        // right now holds it until their grant is stored.
        invitations::close(dataset.id, &grant.user.email).await?;
        Grant::query().filter(Grant::id.eq(grant.id)).delete().await
    })
    .await?;

    Ok(())
}
