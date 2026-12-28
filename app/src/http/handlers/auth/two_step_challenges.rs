//! The second step of signing in, for people who have turned it on.

use laravel::auth::TwoFactor;
use laravel::crypt;
use laravel::hash::Password;
use laravel::inertia;
use laravel::prelude::*;
use laravel::session::Session;

use crate::http::handlers::auth::sessions;
use crate::http::handlers::{datasets, invitations};
use crate::models::User;
use crate::services::invitations::open_or_404;

const INVITATION: &str = "invitation";

#[laravel::auth::page(two_factor_challenge)]
pub async fn create(two_step: TwoFactor<User>) -> laravel::Result<Response> {
    if two_step.challenged_user().await?.is_none() {
        return Ok(redirect!(sessions::create).into_response());
    }

    Ok(inertia::render("auth/TwoStepChallenge", ()).into_response())
}

#[laravel::input]
#[validate(anyone)]
pub struct Challenge {
    #[validate(required)]
    code: Password,
}

pub async fn store(
    two_step: TwoFactor<User>,
    session: Session,
    Valid(form): Valid<Challenge>,
) -> laravel::Result<Redirect> {
    let user = two_step.challenge(&form.code).await?;

    if let Some(token) = session.pull::<String>(INVITATION) {
        let token = crypt::decrypt_string(&token)?;
        // It may have ended, or be left over from someone else who began to sign in here.
        let invited = open_or_404(&token).await.is_ok_and(|open| open.email == user.email);
        if invited {
            return Ok(redirect!(invitations::show, token = &token));
        }
    }

    Ok(Redirect::intended(datasets::index, ()))
}

/// Leads back to an invitation after the code. Encrypted, because the database holds no readable link.
pub fn return_to_invitation(session: &Session, token: &str) -> laravel::Result<()> {
    session.put(INVITATION, crypt::encrypt_string(token)?);

    Ok(())
}
