use laravel::auth::Auth;
use laravel::db;
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::jobs::TellAboutShare;
use crate::models::{Dataset, DatasetKind, Grant, GrantRole, User};
use crate::policies::Visitor;
use crate::services::{access_requests, accounts, groups, invitations};
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct NewGrant {
    #[transform(lowercase)]
    #[validate(required_without(group), prohibits(group), email, max_length(255))]
    pub email: Option<String>,
    /// The name of a group, instead of the address of a person.
    #[validate(max_length(255), Storable)]
    pub group: Option<String>,
    /// Left out, they may only see it, also if they could change it before.
    #[serde(default)]
    pub role: GrantRole,
    /// The moment access ends. A form that asks for a date must send the end of that day where the owner is.
    pub expires_at: Option<Timestamp>,
}

impl NewGrant {
    /// The checked form, for a dataset of this kind of `owner`.
    pub async fn from(request: &Request, owner: &User, kind: DatasetKind) -> laravel::Result<Self> {
        let form = request.validate::<Self>().await?;
        form.check(owner, kind)?;

        Ok(form)
    }

    /// What depends on the owner of the dataset and on the time.
    pub fn check(&self, owner: &User, kind: DatasetKind) -> laravel::Result<()> {
        if self.expires_at.is_some_and(|end| end <= laravel::now().into()) {
            invalid!(expires_at => lang::get!("Choose a date in the future."));
        }
        if self.email.as_ref() == Some(&owner.email) {
            invalid!(email => match kind {
                DatasetKind::Data => lang::get!("You own this dataset, so you already have access."),
                DatasetKind::Images => lang::get!("You own this collection, so you already have access."),
            });
        }

        Ok(())
    }
}

pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let (name, role) = give(&Visitor::of(&auth).await?, &dataset, &request).await?;

    let status = match (role, dataset.kind) {
        (GrantRole::Viewer, DatasetKind::Data) => lang::get!(":name can now see this dataset.", name = name),
        (GrantRole::Editor, DatasetKind::Data) => lang::get!(":name can now edit this dataset.", name = name),
        (GrantRole::Viewer, DatasetKind::Images) => lang::get!(":name can now see this collection.", name = name),
        (GrantRole::Editor, DatasetKind::Images) => lang::get!(":name can now edit this collection.", name = name),
    };

    Ok(Redirect::back().with("status", status))
}

/// Shares a dataset with the person or the group that the form names, and returns their name and role. The caller has made sure
/// that the visitor may, before the form was read. Someone else may own the dataset since, so this checks again.
pub async fn give(visitor: &Visitor, dataset: &Dataset, request: &Request) -> laravel::Result<(String, GrantRole)> {
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let form = NewGrant::from(request, &owner, dataset.kind).await?;

    if form.email.is_none() {
        // The rules of the form ask for one of the two.
        let group = groups::chosen(visitor, form.group.as_deref()).await?;
        db::transaction(async |_| {
            Dataset::locked_or_404(dataset.id, Dataset::managed_by(visitor)).await?;
            groups::gone_is_refused(Grant::give_group(dataset.id, group.id, form.role, form.expires_at).await)
        })
        .await?;

        return Ok((group.name, form.role));
    }

    let Some(person) = give_to(visitor, dataset, &form).await? else {
        invalid!(
            email => lang::get!("Nobody has confirmed an account with this address yet."),
            invite => lang::get!("You can invite them by email."),
        );
    };

    Ok((person.name, form.role))
}

/// Shares a dataset with the account that has this address, if there is one. The caller has checked the form.
/// The dataset must still belong to the visitor.
pub async fn give_to(visitor: &Visitor, dataset: &Dataset, form: &NewGrant) -> laravel::Result<Option<User>> {
    let person = match &form.email {
        Some(email) => accounts::confirmed(email).await?,
        None => None,
    };
    let Some(person) = person else {
        return Ok(None);
    };

    db::transaction(async |_| {
        // An open invitation would later set its own end date.
        invitations::close(dataset.id, &person.email).await?;
        // The lock also keeps two requests at once from both finding no access, and sending an email each.
        Dataset::locked_or_404(dataset.id, Dataset::managed_by(visitor)).await?;
        // Nobody needs an email when only the role or the end date changes.
        let has_access = Grant::query()
            .filter(Grant::dataset_id.eq(dataset.id) & Grant::user_id.eq(person.id) & Grant::active())
            .exists()
            .await?;
        Grant::give(dataset.id, person.id, form.role, form.expires_at).await?;
        access_requests::end_for(dataset.id, person.id).await?;
        if !has_access {
            let (dataset_id, user_id) = (dataset.id, person.id);
            TellAboutShare { dataset_id, user_id }.dispatch().await?;
        }

        Ok(())
    })
    .await?;

    Ok(Some(person))
}

pub async fn destroy(auth: Auth<User>, Params((id, grant)): Params<(Uuid, i64)>) -> laravel::Result<Redirect> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    take_back(&Visitor::of(&auth).await?, &dataset, grant).await?;

    Ok(Redirect::back().with(
        "status",
        lang::get!("Removed. Someone who also has access through a group or a project keeps that."),
    ))
}

/// Ends the access of a person or a group, if the dataset still belongs to the visitor.
pub async fn take_back(visitor: &Visitor, dataset: &Dataset, grant: i64) -> laravel::Result<()> {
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
        if let Some(user) = grant.user.as_ref() {
            invitations::close(dataset.id, &user.email).await?;
        }
        Dataset::locked_or_404(dataset.id, Dataset::managed_by(visitor)).await?;
        Grant::query().filter(Grant::id.eq(grant.id)).delete().await
    })
    .await?;

    Ok(())
}
