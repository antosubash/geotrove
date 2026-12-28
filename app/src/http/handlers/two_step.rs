//! The page where people turn two-step sign-in on and off. Its routes ask for the password first.

use laravel::auth::{TwoFactor, TwoFactorAuthenticatable};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::session::Session;
use serde_json::json;

use crate::models::User;

/// Set for the one page after new recovery codes were made. No later page shows them.
const NEW_CODES: &str = "new_recovery_codes";

pub async fn show(user: Authenticated<User>, two_step: TwoFactor<User>, session: Session) -> laravel::Result<Page> {
    // A very long address does not fit into a QR code. The key works without it.
    let setup = two_step
        .pending()?
        .map(|setup| json!({ "qr_code": setup.qr_code_svg().ok(), "key": setup.secret() }));
    let codes = user.two_factor.as_ref().map(|credentials| credentials.recovery_codes());
    let new_codes = codes.filter(|_| session.has(NEW_CODES));

    Ok(inertia::render(
        "two-step",
        props! {
            "on" => user.has_two_factor(),
            setup,
            "codes_left" => codes.map(<[String]>::len),
            new_codes,
        },
    )
    .encrypt_history(true))
}

/// Starts the setup. Signing in stays as it is until the first code is confirmed.
pub async fn store(two_step: TwoFactor<User>) -> laravel::Result<Redirect> {
    two_step.enable().await?;

    Ok(redirect!(show))
}

#[laravel::input]
#[validate(authenticated)]
pub struct FirstCode {
    #[validate(required)]
    code: Password,
}

pub async fn confirm(two_step: TwoFactor<User>, Valid(form): Valid<FirstCode>) -> laravel::Result<Redirect> {
    two_step.confirm(&form.code).await?;

    Ok(redirect!(show)
        .with("status", "Two-step sign-in is on. All other browsers are signed out.")
        .with(NEW_CODES, true))
}

pub async fn renew_codes(two_step: TwoFactor<User>) -> laravel::Result<Redirect> {
    two_step.regenerate_recovery_codes().await?;

    Ok(redirect!(show)
        .with("status", "The old recovery codes no longer work.")
        .with(NEW_CODES, true))
}

/// Also cancels a setup that is not confirmed yet.
pub async fn destroy(user: Authenticated<User>, two_step: TwoFactor<User>) -> laravel::Result<Redirect> {
    two_step.disable().await?;

    let page = redirect!(show);
    Ok(if user.has_two_factor() {
        page.with("status", "Two-step sign-in is off. All other browsers are signed out.")
    } else {
        page
    })
}
