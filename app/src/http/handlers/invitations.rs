use laravel::auth::{Auth, MustVerifyEmail, TwoFactorRequired};
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::auth::two_step_challenges;
use crate::http::handlers::datasets;
use crate::http::handlers::grants::NewGrant;
use crate::mail::Contact;
use crate::models::{Dataset, Invitation, User};
use crate::policies::Visitor;
use crate::services::invitations::{self, Details, Offer};
use crate::validation::Storable;

pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let dataset = Dataset::managed_or_404(&auth, id).await?;
    let owner = User::find_or_fail(dataset.owner_id).await?;
    let form = NewGrant::from(&request, &owner, dataset.kind).await?;
    let Some(email) = form.email else {
        invalid!(email => lang::get!("Only a person can be invited by email."));
    };

    let offer = Offer {
        dataset: &dataset,
        owner: &owner,
        role: form.role,
        access_until: form.expires_at,
    };
    invitations::invite(&email, Some(offer)).await?;

    Ok(Redirect::back().with(
        "status",
        lang::get!("We've sent an invitation to :email.", email = email),
    ))
}

pub async fn destroy(auth: Auth<User>, Params((id, invitation)): Params<(Uuid, Uuid)>) -> laravel::Result<Redirect> {
    let dataset = Dataset::managed_or_404(&auth, id).await?;

    let removed = Invitation::query()
        .filter(Invitation::id.eq(invitation) & Invitation::dataset_id.eq(dataset.id) & Invitation::unanswered())
        .delete()
        .await?;
    if removed == 0 {
        return Err(laravel::abort(404));
    }

    Ok(Redirect::back().with("status", lang::get!("Invitation withdrawn.")))
}

/// The secret is in the query, because the log of requests holds the path.
#[laravel::query]
pub struct Link {
    #[default]
    token: String,
}

/// What the visitor has to do to accept.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    /// Choose a name and a password. This is also for an account that was never confirmed, because
    /// anyone could have registered it.
    Join,
    /// Give the password of their account.
    LogIn,
    /// Nothing more: they are signed in.
    Accept,
    /// Sign out first: this account has another address.
    Other,
}

impl Step {
    async fn of(auth: &Auth<User>, invitation: &Invitation) -> laravel::Result<Self> {
        let visitor = auth.user().await?;
        if visitor
            .as_ref()
            .is_some_and(|visitor| visitor.email != invitation.email)
        {
            return Ok(Self::Other);
        }

        let invited = User::query().filter(User::email.eq(&invitation.email)).first().await?;

        Ok(match invited {
            Some(account) if account.has_verified_email() && visitor.is_some() => Self::Accept,
            Some(account) if account.has_verified_email() => Self::LogIn,
            _ => Self::Join,
        })
    }
}

pub async fn show(auth: Auth<User>, Query(Link { token }): Query<Link>) -> laravel::Result<Page> {
    let invitation = invitations::open_or_404(&token).await?;
    let step = Step::of(&auth, &invitation).await?;
    let inviter = match invitation.invited_by {
        Some(id) => User::find(id).await?.as_ref().map(Contact::from),
        None => None,
    };

    Ok(inertia::render(
        "invitations/show",
        props! { token, "email" => invitation.email, inviter, step },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct Token {
    token: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct NewAccount {
    #[validate(required, max_length(255), Storable)]
    name: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

#[laravel::input]
#[validate(anyone)]
pub struct ExistingAccount {
    #[validate(required)]
    password: Password,
}

pub async fn accept(auth: Auth<User>, request: Request) -> laravel::Result<Redirect> {
    // The link comes before the form, so that a link that does not work always answers the same.
    let token = request.validate::<Token>().await?.token.unwrap_or_default();
    let invitation = invitations::open_or_404(&token).await?;

    let details = match Step::of(&auth, &invitation).await? {
        Step::Join => {
            let form = request.validate::<NewAccount>().await?;
            Some(Details {
                name: form.name,
                password: hash::make(&form.password).await?,
            })
        }
        Step::LogIn => {
            let form = request.validate::<ExistingAccount>().await?;
            if let Err(error) = auth.attempt(&invitation.email, &form.password).await {
                if error.downcast_ref::<TwoFactorRequired>().is_some() {
                    two_step_challenges::return_to_invitation(request.session()?, &token)?;
                }
                return Err(error);
            }
            None
        }
        Step::Accept => None,
        Step::Other => {
            invalid!(email => lang::get!("This invitation is for another address. Log out first."));
        }
    };
    let joined = details.is_some();

    let (user, dataset) = invitations::accept(&token, details).await?;
    if joined {
        auth.login(&user).await?;
    }

    // Its end date may have passed already.
    let visible = match dataset {
        Some(id) => {
            let visitor = Visitor::in_browser(Some(user));
            Dataset::query()
                .filter(Dataset::id.eq(id) & Dataset::visible_to(&visitor))
                .exists()
                .await?
        }
        None => false,
    };

    Ok(match dataset {
        Some(id) if visible => redirect!(datasets::show, id),
        _ if invitation.invited_by.is_some() => redirect!(datasets::index).with(
            "status",
            lang::get!("The dataset you were invited to is no longer shared with you."),
        ),
        _ => redirect!(datasets::index).with("status", lang::get!("Your account is ready.")),
    })
}
