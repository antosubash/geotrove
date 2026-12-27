use laravel::auth::{Auth, MustVerifyEmail};
use laravel::model::row;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::models::{Dataset, Grant, User};

#[laravel::input]
#[validate(anyone)]
pub struct NewGrant {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    /// The moment access ends. A form that asks for a date must send the end of that day where the owner is.
    expires_at: Option<Timestamp>,
}

pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let form = request.validate::<NewGrant>().await?;

    if form.expires_at.is_some_and(|end| end <= laravel::now().into()) {
        invalid!(expires_at => "Choose a date in the future.");
    }

    let person = User::query().filter(User::email.eq(&form.email)).first().await?;
    // An unconfirmed address answers like an unknown one, so nobody learns who has started to register.
    let Some(person) = person.filter(|person| person.has_verified_email()) else {
        invalid!(email => "Ask them to create an account and confirm their email first.");
    };

    if person.id == dataset.owner_id {
        invalid!(email => "You own this dataset, so you already have access.");
    }

    // One statement, so that sharing twice at once changes the end date instead of failing.
    Grant::upsert(
        [row!(Grant {
            dataset_id: dataset.id,
            user_id: person.id,
            expires_at: form.expires_at,
        })],
        (Grant::dataset_id, Grant::user_id),
        [Grant::expires_at],
    )
    .await?;

    Ok(Redirect::back().with("status", format!("{} can now see this dataset.", person.name)))
}

pub async fn destroy(auth: Auth<User>, Params((id, grant)): Params<(Uuid, i64)>) -> laravel::Result<Redirect> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;

    // The database counts up to what fits an i64, so take one and refuse the rest as not found.
    let grant = u64::try_from(grant).map_err(|_| laravel::abort(404))?;
    let removed = Grant::query()
        .filter(Grant::id.eq(grant) & Grant::dataset_id.eq(dataset.id))
        .delete()
        .await?;
    if removed == 0 {
        return Err(laravel::abort(404));
    }

    Ok(Redirect::back().with("status", "Access removed."))
}
