//! Invitations by email.
//!
//! The link goes only to the invited address, so whoever opens it reads that mailbox. This is what
//! confirms the address of the account. The person who invites never gets to see the link.

use laravel::auth::social::Provider;
use laravel::auth::{MustVerifyEmail, RememberToken};
use laravel::db::{self, Condition};
use laravel::hash::PasswordHash;
use laravel::lang;
use laravel::model::{create, row, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::http::handlers::invitations;
use crate::mail::{Contact, InvitationEmail, lines_of};
use crate::models::{Dataset, Grant, GrantRole, Invitation, User};
use crate::policies::Visitor;
use crate::services::access_requests;
use crate::services::hex_sha256;
use crate::services::institute_brand;
use crate::services::language;

/// How many days a link works.
const DAYS: i64 = 14;

/// This many letters and digits hold as much chance as 32 random bytes.
const TOKEN_LENGTH: usize = 43;

/// What the owner of a dataset offers. `accounts:invite` offers only an account.
pub struct Offer<'a> {
    pub dataset: &'a Dataset,
    pub owner: &'a User,
    pub role: GrantRole,
    pub access_until: Option<Timestamp>,
}

/// Sends an invitation. It replaces an earlier one to the same address for the same dataset.
pub async fn invite(email: &str, offer: Option<Offer<'_>>) -> laravel::Result<()> {
    send(email, offer, None).await
}

/// What goes back to someone who asked without an account.
pub struct Reply<'a> {
    pub text: Option<&'a str>,
    /// The one in which they asked.
    pub language: Option<&'a str>,
}

/// Invites someone who has asked for the dataset.
pub async fn answer_with(email: &str, offer: Offer<'_>, reply: Reply<'_>) -> laravel::Result<()> {
    send(email, Some(offer), Some(reply)).await
}

async fn send(email: &str, offer: Option<Offer<'_>>, reply: Option<Reply<'_>>) -> laravel::Result<()> {
    let token = laravel::str::random(TOKEN_LENGTH);
    let dataset_id = offer.as_ref().map(|offer| offer.dataset.id);

    db::transaction(async |_| {
        if dataset_id.is_none() {
            // The unique index below does not compare rows without a dataset.
            Invitation::query()
                .filter(Invitation::email.eq(email) & Invitation::dataset_id.is_null())
                .delete()
                .await?;
        }

        if let Some(offer) = &offer {
            hold(offer.dataset.id, email).await?;
            // Someone else may own it since the form was opened.
            let inviter = Visitor::in_browser(Some(offer.owner.clone()));
            Dataset::locked_or_404(offer.dataset.id, Dataset::managed_by(&inviter)).await?;
            if reply.is_none() {
                access_requests::end_for_guest(offer.dataset.id, email).await?;
            }
        }

        // One statement, so that inviting twice at once does not fail.
        Invitation::upsert(
            [row!(Invitation {
                dataset_id: dataset_id,
                email: email,
                token_hash: hex_sha256(&token),
                invited_by: offer.as_ref().map(|offer| offer.owner.id),
                role: offer.as_ref().map(|offer| offer.role).unwrap_or_default(),
                access_until: offer.as_ref().and_then(|offer| offer.access_until),
                expires_at: laravel::now().plus(DAYS.days()),
                accepted_at: None::<Timestamp>,
            })],
            (Invitation::dataset_id, Invitation::email),
            (
                Invitation::token_hash,
                Invitation::invited_by,
                Invitation::role,
                Invitation::access_until,
                Invitation::expires_at,
                Invitation::accepted_at,
            ),
        )
        .await?;

        let language = match reply.as_ref().and_then(|reply| reply.language) {
            Some(language) => language,
            None => language::of_reader(None).await?,
        };

        institute_brand::show_in_emails().await?;
        laravel::mail::to(email)
            .locale(language)
            .queue(InvitationEmail {
                app: laravel::config().app.name.clone(),
                inviter: offer.as_ref().map(|offer| Contact::from(offer.owner)),
                lines: lines_of(reply.and_then(|reply| reply.text)),
                url: route!(invitations::show, token = &token)?,
                days: DAYS,
            })
            .await
    })
    .await
}

/// Locks an earlier invitation. It comes before the dataset, as when that is deleted.
pub async fn hold(dataset_id: Uuid, email: &str) -> laravel::Result<()> {
    Invitation::query()
        .filter(Invitation::dataset_id.eq(dataset_id) & Invitation::email.eq(email))
        .lock_for_update()
        .get()
        .await?;

    Ok(())
}

/// Makes the link to one dataset useless, whether or not it was used.
pub async fn close(dataset_id: Uuid, email: &str) -> laravel::Result<()> {
    Invitation::query()
        .filter(Invitation::dataset_id.eq(dataset_id) & Invitation::email.eq(email))
        .delete()
        .await?;

    Ok(())
}

/// The invitation behind a link that still works. Every other link gets the same answer.
pub async fn open_or_404(token: &str) -> laravel::Result<Invitation> {
    Invitation::query()
        .filter(opens(token))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))
}

fn opens(token: &str) -> Condition {
    Invitation::token_hash.eq(hex_sha256(token)) & Invitation::open()
}

/// What an invited person chose for their account.
pub struct Details {
    pub name: String,
    pub password: PasswordHash,
}

/// Uses up the invitation. Returns the account, and the dataset if it is now shared with them.
///
/// Without `details`, the account must exist and have a confirmed address, and the caller must have
/// checked that its owner is asking.
pub async fn accept(token: &str, details: Option<Details>) -> laravel::Result<(User, Option<Uuid>)> {
    db::transaction(async |_| {
        // Whoever comes second waits here, and then finds no open invitation.
        let mut invitation = Invitation::query()
            .filter(opens(token))
            .lock_for_update()
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let user = settle_account(&invitation.email, details).await?;
        update!(invitation {
            accepted_at: laravel::now()
        })
        .await?;

        let Some(dataset_id) = still_offered(&invitation).await? else {
            return Ok((user, None));
        };
        // Owners who take the address that they once invited need no grant on their own dataset.
        if invitation.invited_by != Some(user.id) {
            Grant::give(dataset_id, user.id, invitation.role, invitation.access_until).await?;
            access_requests::end_for(dataset_id, &user).await?;
        }

        Ok((user, Some(dataset_id)))
    })
    .await
}

async fn settle_account(email: &str, details: Option<Details>) -> laravel::Result<User> {
    let existing = User::query()
        .filter(User::email.eq(email))
        .lock_for_update()
        .first()
        .await?;

    if existing.as_ref().is_some_and(|user| user.disabled_at.is_some()) {
        invalid!(email => lang::get!("This account is disabled. Ask an administrator for help."));
    }

    match (existing, details) {
        (Some(user), None) if user.has_verified_email() => Ok(user),
        // Anyone could have registered this address, so nothing they chose may stay. A new password
        // also ends every session and remembered sign-in.
        (Some(mut user), Some(details)) if !user.has_verified_email() => {
            update!(user {
                name: details.name,
                password: details.password,
                remember_token: None::<RememberToken>,
                provider: None::<Provider>,
                provider_id: None::<String>,
                staff_until: None::<Timestamp>,
                email_verified_at: laravel::now(),
            })
            .await?;

            Ok(user)
        }
        (None, Some(details)) => {
            let created = create!(User {
                name: details.name,
                email: email,
                password: details.password,
                email_verified_at: laravel::now(),
            })
            .await;

            match created {
                Err(error) if db::is_unique_violation(&error) => changed_meanwhile(),
                created => created,
            }
        }
        _ => changed_meanwhile(),
    }
}

/// The account was made or confirmed between showing the form and sending it.
fn changed_meanwhile<T>() -> laravel::Result<T> {
    invalid!(email => lang::get!("This account has just changed. Open the link from your email again."));
}

/// The dataset, if whoever offered it may still share it.
async fn still_offered(invitation: &Invitation) -> laravel::Result<Option<Uuid>> {
    let (Some(dataset_id), Some(invited_by)) = (invitation.dataset_id, invitation.invited_by) else {
        return Ok(None);
    };
    let inviter = User::find(invited_by).await?;
    let offered = Dataset::query()
        .filter(Dataset::id.eq(dataset_id) & Dataset::managed_by(&Visitor::in_browser(inviter)))
        // Keeps it from being deleted before the grant is stored.
        .shared_lock()
        .first()
        .await?;

    Ok(offered.map(|dataset| dataset.id))
}
