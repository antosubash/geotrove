//! Console commands and the schedule.

mod settings;

use laravel::auth::MustVerifyEmail;
use laravel::console::{Console, command};
use laravel::model::update;
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};
use laravel::time::Timestamp;
use laravel::validation::{Validate, ValidationError};

use crate::models::User;
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::scratch::Scratch;
use crate::services::{
    accounts, conversions, covering, deletions, images, imports, invitations, leftovers, originals, proposals, reports,
    uploads, usage, warnings,
};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("uploads:clean").daily().without_overlapping();
    schedule.command("auth:prune-tokens").daily().without_overlapping();
    schedule.command("proposals:clean").daily().without_overlapping();
    schedule.command("reports:tell").daily_at("06:00").without_overlapping();
    schedule.command("leftovers:clean").daily().without_overlapping();
    schedule.command("usage:count").daily_at("01:00").without_overlapping();
    schedule.command("conversions:clean").hourly().without_overlapping();
    schedule.command("deletions:clean").hourly().without_overlapping();
    schedule
        .command("health:check")
        .every_five_minutes()
        .without_overlapping();
}

/// Remove uploads that have received nothing for 7 days.
#[command("uploads:clean")]
pub async fn clean_uploads(files: Inject<LargeFiles>, console: &mut Console) -> laravel::Result<()> {
    let removed = uploads::give_up_abandoned(&files, laravel::now().minus(7.days()).into()).await?;
    console.success(format!("Unfinished uploads removed: {removed}."));

    Ok(())
}

/// Remove what AI assistants proposed more than 30 days ago.
#[command("proposals:clean")]
pub async fn clean_proposals(console: &mut Console) -> laravel::Result<()> {
    let removed = proposals::remove_old().await?;
    console.success(format!("Old proposals removed: {removed}."));

    Ok(())
}

/// Tell those who check collections by email about reports that they were not told about yet.
#[command("reports:tell")]
pub async fn tell_about_reports(console: &mut Console) -> laravel::Result<()> {
    let people = reports::tell().await?;
    console.success(format!(
        "People with waiting reports: {people}. Each gets an email if there is news."
    ));

    Ok(())
}

/// Remove failed emails and jobs, ended invitations, unanswered requests for access and unread answers of charts, after the days in the setting `leftovers_days`.
#[command("leftovers:clean")]
pub async fn clean_leftovers(console: &mut Console) -> laravel::Result<()> {
    let removed = leftovers::remove_old().await?;
    console.success(format!(
        "Failed jobs removed: {}. Ended invitations removed: {}. Ended requests for access removed: {}. Unread \
         answers of charts removed: {}.",
        removed.failed_jobs, removed.invitations, removed.access_requests, removed.chart_answers
    ));

    Ok(())
}

/// Count how often datasets were opened and downloaded on the days that are over.
#[command("usage:count")]
pub async fn count_usage(console: &mut Console) -> laravel::Result<()> {
    usage::count().await?;
    console.success("Counted.");

    Ok(())
}

/// Send lost imports, conversions and photos to cover again, and remove what these left behind.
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
    conversions::remove_failed_maps(&files).await?;
    images::clean_up(None).await?;
    let covering = covering::send_again().await?;
    covering::remove_replaced(&files).await?;
    console.success(format!(
        "Imports sent again: {imports}. Conversions sent again: {sent}, cleaned up: {removed}. Collections of photos sent \
         again: {covering}."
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
    let Some(mut user) = account(&email, !remove, console).await? else {
        return Ok(1);
    };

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

/// The longest that someone counts as staff by hand.
const MOST_DAYS: u16 = 366;

/// Say how many days someone counts as staff, who see what is open to all staff. 0 ends it. Signing in with an institute
/// account can make them staff too, whatever this says.
#[command("accounts:staff")]
pub async fn staff(
    /// The email address of the account.
    email: String,
    /// From now on. At most 366, so that people who leave lose access by themselves.
    #[arg(long)]
    days: u16,
    console: &mut Console,
) -> laravel::Result<u8> {
    if days > MOST_DAYS {
        console.error(format!("Choose at most {MOST_DAYS} days."));
        return Ok(1);
    }
    let email = email.to_lowercase();
    let Some(mut user) = account(&email, days > 0, console).await? else {
        return Ok(1);
    };

    let until: Option<Timestamp> = (days > 0).then(|| laravel::now().plus(i64::from(days).days()).into());
    update!(user {
        staff_by_hand_until: until
    })
    .await?;
    console.success(if until.is_some() {
        format!("{email} counts as staff for {days} days.")
    } else {
        format!("{email} no longer counts as staff by this command.")
    });

    Ok(0)
}

/// The account with this address. `gives` says that it is about to get a right, which only a working one may.
async fn account(email: &str, gives: bool, console: &mut Console) -> laravel::Result<Option<User>> {
    let Some(user) = User::query().filter(User::email.eq(email)).first().await? else {
        console.error("There is no account with this address.");
        return Ok(None);
    };
    if gives && Visitor::in_browser(Some(user.clone())).account().is_none() {
        console.error("This account is disabled, or its address is not confirmed yet.");
        return Ok(None);
    }

    Ok(Some(user))
}

/// Remove files of deleted datasets and photos that are still in the storage, and originals of photos checked long ago.
#[command("deletions:clean")]
pub async fn clean_deletions(files: Inject<LargeFiles>, console: &mut Console) -> laravel::Result<()> {
    let done = deletions::clean(&files).await?;
    let photos = deletions::clean_photos(&files).await?;
    originals::announce().await?;
    let originals = originals::end_old(&files).await?;
    originals::remove_ended().await?;
    console.success(format!(
        "Deleted versions without any files left: {done}. Deleted photos: {photos}. Originals of checked photos that ended: \
         {originals}."
    ));

    Ok(())
}

/// Look for faults, such as a full disk or a missing backup, and tell the administrators.
#[command("health:check")]
pub async fn check_health(scratch: Inject<Scratch>, console: &mut Console) -> laravel::Result<()> {
    warnings::check(&scratch).await?;
    console.success("Checked.");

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
