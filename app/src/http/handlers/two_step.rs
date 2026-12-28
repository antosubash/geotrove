//! The page where people turn two-step sign-in on and off. Its routes ask for the password first.

use laravel::auth::{TwoFactor, TwoFactorAuthenticatable};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;
use laravel::session::Session;
use serde_json::json;

use crate::models::User;
use crate::services::accounts;

/// Set until a page has shown the new recovery codes. No later page shows them.
const NEW_CODES: &str = "new_recovery_codes";

/// The address of the page that `require_two_step` led away from. It is offered beside the new recovery codes, because
/// going there at once would leave them unread.
pub const WANTED_PAGE: &str = "wanted_page";

pub async fn show(user: Authenticated<User>, two_step: TwoFactor<User>, session: Session) -> laravel::Result<Page> {
    // A very long address does not fit into a QR code. The key works without it.
    let setup = two_step
        .pending()?
        .map(|setup| json!({ "qr_code": setup.qr_code_svg().ok(), "key": setup.secret(), "url": setup.otpauth_url() }));
    let codes = user.two_factor.as_ref().map(|credentials| credentials.recovery_codes());
    let new_codes = codes.filter(|_| session.pull::<bool>(NEW_CODES).is_some());
    let wanted_page = new_codes.and_then(|_| session.pull::<String>(WANTED_PAGE));

    Ok(inertia::render(
        "two-step",
        props! {
            "on" => user.has_two_factor(),
            "is_required" => accounts::must_set_up_two_step(&user).await?,
            setup,
            "codes_left" => codes.map(<[String]>::len),
            new_codes,
            wanted_page,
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

pub async fn confirm(
    two_step: TwoFactor<User>,
    session: Session,
    Valid(form): Valid<FirstCode>,
) -> laravel::Result<Redirect> {
    two_step.confirm(&form.code).await?;
    session.put(NEW_CODES, true);

    Ok(redirect!(show).with(
        "status",
        lang::get!("Two-step sign-in is on. All other browsers are signed out."),
    ))
}

pub async fn renew_codes(two_step: TwoFactor<User>, session: Session) -> laravel::Result<Redirect> {
    two_step.regenerate_recovery_codes().await?;
    session.put(NEW_CODES, true);

    Ok(redirect!(show).with("status", lang::get!("The old recovery codes no longer work.")))
}

/// Also cancels a setup that is not confirmed yet.
pub async fn destroy(user: Authenticated<User>, two_step: TwoFactor<User>) -> laravel::Result<Redirect> {
    two_step.disable().await?;

    let page = redirect!(show);
    Ok(if user.has_two_factor() {
        page.with(
            "status",
            lang::get!("Two-step sign-in is off. All other browsers are signed out."),
        )
    } else {
        page
    })
}
