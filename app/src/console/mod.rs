//! Console commands and the schedule.

mod settings;

use laravel::auth::MustVerifyEmail;
use laravel::console::{Console, command};
use laravel::model::update;
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};
use laravel::validation::{Validate, ValidationError};

use crate::models::User;
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::scratch::Scratch;
use crate::services::{accounts, conversions, deletions, images, imports, invitations, uploads};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("uploads:clean").daily().without_overlapping();
    schedule.command("auth:prune-tokens").daily().without_overlapping();
    schedule.command("conversions:clean").hourly().without_overlapping();
    schedule.command("deletions:clean").hourly().without_overlapping();
}

/// Remove uploads that have received nothing for 7 days.
#[command("uploads:clean")]
pub async fn clean_uploads(files: Inject<LargeFiles>, console: &mut Console) -> laravel::Result<()> {
    let removed = uploads::give_up_abandoned(&files, laravel::now().minus(7.days()).into()).await?;
    console.success(format!("Unfinished uploads removed: {removed}."));

    Ok(())
}

/// Send lost imports and conversions again, and remove what conversions left on the scratch disk.
#[command("conversions:clean")]
pub async fn clean_conversions(
    scratch: Inject<Scratch>,
    files: Inject<LargeFiles>,
    console: &mut Console,
) -> laravel::Result<()> {
    // First, because it also works while the converter does not answer.
    let imports = imports::send_again().await?;
    let sent = conversions::send_again().await?;
    imports::remove_leftovers(&files).await?;
    let removed = conversions::remove_leftovers(&scratch).await?;
    images::clean_up(None).await?;
    console.success(format!(
        "Imports sent again: {imports}. Conversions sent again: {sent}, cleaned up: {removed}."
    ));

    Ok(())
}

/// Make someone an administrator, who manages accounts but sees no private data by that.
#[command("accounts:admin")]
pub async fn administer(
    /// The email address of the account.
    email: String,
    /// Take the role away instead.
    #[arg(long)]
    remove: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let email = email.to_lowercase();
    let Some(mut user) = User::query().filter(User::email.eq(&email)).first().await? else {
        console.error("There is no account with this address.");
        return Ok(1);
    };
    if !remove && Visitor::in_browser(Some(user.clone())).account().is_none() {
        console.error("This account is disabled, or its address is not confirmed yet.");
        return Ok(1);
    }

    update!(user { is_admin: !remove }).await?;
    console.success(if remove {
        format!("{email} is no longer an administrator.")
    } else {
        format!("{email} is now an administrator.")
    });

    Ok(0)
}

/// Turn off two-step sign-in for someone who has lost their phone and their recovery codes.
#[command("accounts:two-step-off")]
pub async fn end_two_step(
    /// The email address of the account.
    email: Option<String>,
    /// Turn it off for everyone, after a restore with another `APP_KEY`.
    #[arg(long, conflicts_with = "email", required_unless_present = "email")]
    all: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let email = email.map(|email| email.to_lowercase());
    let ended = accounts::end_two_step(email.as_deref()).await?;
    if !all && ended == 0 {
        console.error("No account with this address uses two-step sign-in.");
        return Ok(1);
    }
    console.success(format!(
        "Two-step sign-in is off for {ended} account(s), which are signed out in every browser."
    ));

    Ok(0)
}

/// Remove files of deleted datasets that are still in the storage.
#[command("deletions:clean")]
pub async fn clean_deletions(files: Inject<LargeFiles>, console: &mut Console) -> laravel::Result<()> {
    let done = deletions::clean(&files).await?;
    console.success(format!("Deleted versions without any files left: {done}."));

    Ok(())
}

#[derive(Validate)]
struct Invitee {
    #[validate(required, email, max_length(255))]
    email: String,
}

/// Send someone an invitation to create an account, also while `open_registration` is false.
#[command("accounts:invite")]
pub async fn invite(
    /// The email address of the person.
    email: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let invitee = Invitee {
        email: email.to_lowercase(),
    };
    match invitee.validate().await {
        Ok(()) => {}
        Err(ValidationError::Invalid(_)) => {
            console.error("This is not an email address.");
            return Ok(1);
        }
        Err(ValidationError::Failed(error)) => return Err(error),
    }

    let person = User::query().filter(User::email.eq(&invitee.email)).first().await?;
    if person.is_some_and(|person| person.has_verified_email()) {
        console.error("This person already has an account.");
        return Ok(1);
    }

    invitations::invite(&invitee.email, None).await?;
    console.success(format!("Invitation sent to {}.", invitee.email));

    Ok(0)
}
