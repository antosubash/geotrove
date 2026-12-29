//! What administrators are warned about: faults that nobody would otherwise see without reading logs.
//!
//! Each kind has one row in `warnings`, so one fault gives one warning, however often it is found. `health:check` looks
//! for them, except for failed emails, which the mailer notes as they happen. Nothing here names a dataset or a file.

use laravel::auth::Authorizable;
use laravel::db::{self, FromRow, col};
use laravel::feature;
use laravel::lang;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::http::handlers::admin;
use crate::mail::WarningEmail;
use crate::models::{DatasetVersion, Status, User};
use crate::policies::{AdminPolicy, Visitor};
use crate::services::institute_brand;
use crate::services::language;
use crate::services::reviews;
use crate::services::scratch::Scratch;
use crate::settings;

/// How long one warning email speaks for its kind.
const HOURS_BETWEEN_EMAILS: i64 = 24;

/// A conversion that failed by the server's fault stays failed, so its warning ends after this time.
const HOURS_A_FAILURE_COUNTS: i64 = 24;

/// How long the screens show a fault that is over.
const DAYS_SHOWN: i64 = 7;

#[derive(Clone, Copy)]
enum Kind {
    Disk,
    Backup,
    ConversionsStuck,
    ConversionsFailed,
    Reviewers,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Disk => "disk",
            Kind::Backup => "backup",
            Kind::ConversionsStuck => "conversions_stuck",
            Kind::ConversionsFailed => "conversions_failed",
            Kind::Reviewers => "reviewers",
        }
    }
}

fn title(kind: &str) -> &'static str {
    match kind {
        "disk" => "The disk is nearly full",
        "backup" => "Backups need attention",
        "conversions_stuck" => "Conversions are stuck",
        "conversions_failed" => "Conversions fail",
        "reviewers" => "Nobody can review datasets",
        "email" => "Emails cannot be sent",
        _ => "Something needs attention",
    }
}

/// A stored message in the language of the reader. It is stored in English, because it is written without one, so its
/// numbers are taken out to find the sentence in `lang/`.
fn in_readers_language(message: &str) -> String {
    let (sentence, numbers) = without_numbers(message);

    numbers
        .iter()
        .zip(NUMBERS)
        .fold(lang::get!(&sentence), |text, (number, name)| text.replace(name, number))
}

/// What stands for the numbers of a message, in the order in which they come.
const NUMBERS: [&str; 2] = [":first", ":second"];

fn without_numbers(message: &str) -> (String, Vec<&str>) {
    let mut sentence = String::new();
    let mut numbers = Vec::new();
    let mut rest = message;
    while let Some(start) = rest.find(|letter: char| letter.is_ascii_digit()) {
        let end = rest[start..]
            .find(|letter: char| !letter.is_ascii_digit())
            .map_or(rest.len(), |length| start + length);
        let Some(name) = NUMBERS.get(numbers.len()) else {
            break;
        };
        sentence.push_str(&rest[..start]);
        sentence.push_str(name);
        numbers.push(&rest[start..end]);
        rest = &rest[end..];
    }
    sentence.push_str(rest);

    (sentence, numbers)
}

/// What a check found.
enum Found {
    Fault(String),
    /// Nothing is wrong. The sentence says what is known now, for those who were told of a fault.
    Fine(String),
    /// Nobody asks any more, so nothing can be said about a fault that was noted before.
    Off,
}

#[derive(FromRow)]
struct Row {
    since: Timestamp,
    ended_at: Option<Timestamp>,
    emailed_at: Option<Timestamp>,
    announced: bool,
}

/// Looks for every fault. Trouble with one check does not keep the others.
pub async fn check(scratch: &Scratch) -> laravel::Result<()> {
    let found = [
        (Kind::Disk, disk(scratch).await),
        (Kind::Backup, backup().await),
        (Kind::ConversionsStuck, stuck_conversions().await),
        (Kind::ConversionsFailed, failed_conversions().await),
        (Kind::Reviewers, missing_reviewers().await),
    ];
    for (kind, fault) in found {
        let noted = match fault {
            Ok(fault) => note(kind, fault).await,
            Err(error) => Err(error),
        };
        noted.unwrap_or_else(laravel::report);
    }

    let now: Timestamp = laravel::now().into();
    db::query!("UPDATE monitoring SET checked_at = {now}").update().await?;

    Ok(())
}

async fn disk(scratch: &Scratch) -> laravel::Result<Found> {
    let Some(least) = feature::value(settings::disk_warning).await? else {
        return Ok(Found::Off);
    };
    let free = scratch.free_percent()?;

    Ok(if free < i64::from(least.get()) {
        Found::Fault(format!("Only {free}% of the disk is free."))
    } else {
        Found::Fine(format!("{free}% of the disk is free."))
    })
}

#[derive(FromRow)]
struct Backups {
    installed_at: Timestamp,
    backup_succeeded_at: Option<Timestamp>,
    backup_failed_at: Option<Timestamp>,
}

async fn backup() -> laravel::Result<Found> {
    let backups: Option<Backups> = db::table("monitoring").first().await?;
    let Some(backups) = backups else {
        return Ok(Found::Off);
    };
    if backups.backup_failed_at > backups.backup_succeeded_at {
        return Ok(Found::Fault("The last backup failed.".to_owned()));
    }
    let most = feature::value(settings::backup_warning).await?;
    // A new system has this long to make its first one.
    let last = backups.backup_succeeded_at.unwrap_or(backups.installed_at);
    let late_after = most.filter(|most| last < Timestamp::from(laravel::now().minus(most.get().hours())));
    let Some(most) = late_after else {
        let row: Option<Row> = db::table("warnings").filter(col("kind").eq("backup")).first().await?;
        // A warning can also end because the limit was raised or turned off. Only a backup since it began is news.
        return Ok(match row.filter(|row| row.ended_at.is_none()) {
            Some(row) if backups.backup_succeeded_at < Some(row.since) => Found::Off,
            _ => Found::Fine("A backup has finished.".to_owned()),
        });
    };

    Ok(Found::Fault(match backups.backup_succeeded_at {
        Some(_) => format!("No backup has finished for more than {} hours.", most.get()),
        None => "No backup has finished yet.".to_owned(),
    }))
}

async fn stuck_conversions() -> laravel::Result<Found> {
    let Some(most) = feature::value(settings::conversion_warning).await? else {
        return Ok(Found::Off);
    };
    let hours = most.get();
    let before: Timestamp = laravel::now().minus(hours.hours()).into();
    let count = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(Status::Converting) & DatasetVersion::updated_at.lt(before))
        .count()
        .await?;
    if count == 0 {
        return Ok(Found::Fine(format!(
            "No conversion has been waiting or running for more than {hours} hours."
        )));
    }
    let what = if count == 1 {
        "conversion has"
    } else {
        "conversions have"
    };

    Ok(Found::Fault(format!(
        "{count} {what} not ended after more than {hours} hours."
    )))
}

/// While nobody can review, nothing new goes to everyone.
async fn missing_reviewers() -> laravel::Result<Found> {
    let Some(reviewers) = reviews::reviewers().await? else {
        return Ok(Found::Off);
    };

    Ok(if reviews::has_people(&reviewers).await? {
        Found::Fine("Someone can review datasets again.".to_owned())
    } else {
        Found::Fault("The group that reviews datasets does not exist, or holds only administrators. No dataset can become public until that changes.".to_owned())
    })
}

/// Only those without a reason: where there is one, the file is to blame and its owner reads why.
async fn failed_conversions() -> laravel::Result<Found> {
    let after: Timestamp = laravel::now().minus(HOURS_A_FAILURE_COUNTS.hours()).into();
    let count = DatasetVersion::query()
        .filter(
            DatasetVersion::status.eq(Status::Failed)
                & DatasetVersion::failure_reason.is_null()
                & DatasetVersion::updated_at.gt(after),
        )
        .count()
        .await?;
    // Not that it works again: a failed version stays failed, and nobody may have tried since.
    if count == 0 {
        return Ok(Found::Fine(format!(
            "No conversion or import has failed because of the server in the last {HOURS_A_FAILURE_COUNTS} hours."
        )));
    }
    let what = if count == 1 {
        "conversion or import"
    } else {
        "conversions or imports"
    };

    Ok(Found::Fault(format!(
        "{count} {what} failed in the last {HOURS_A_FAILURE_COUNTS} hours because of the server."
    )))
}

/// Stores what a check found, and emails the administrators when that is news.
async fn note(kind: Kind, found: Found) -> laravel::Result<()> {
    let name = kind.name();
    if let Found::Off = found {
        return forget(name).await;
    }
    let row: Option<Row> = db::table("warnings").filter(col("kind").eq(name)).first().await?;
    let now: Timestamp = laravel::now().into();
    let is_open = row.as_ref().is_some_and(|row| row.ended_at.is_none());
    let mut emailed_at = row.as_ref().and_then(|row| row.emailed_at);
    let mut announced = row.as_ref().is_some_and(|row| row.announced);

    let message = match found {
        Found::Fault(message) => message,
        Found::Fine(message) if is_open => {
            if announced {
                email(name, &message, true).await?;
            }
            db::query!(
                "UPDATE warnings SET message = {message}, ended_at = {now}, announced = false WHERE kind = {name}"
            )
            .update()
            .await?;
            return Ok(());
        }
        Found::Fine(_) | Found::Off => return Ok(()),
    };

    let since = row.filter(|_| is_open).map_or(now, |row| row.since);
    let day_ago: Timestamp = laravel::now().minus(HOURS_BETWEEN_EMAILS.hours()).into();
    // A fault that comes and goes must not send an email each time.
    if emailed_at.is_none_or(|at| at <= day_ago) && email(name, &message, false).await? {
        emailed_at = Some(now);
        announced = true;
    }
    db::query!(
        "INSERT INTO warnings (kind, message, since, emailed_at, announced)
         VALUES ({name}, {message}, {since}, {emailed_at}, {announced})
         ON CONFLICT (kind) DO UPDATE SET message = excluded.message, since = excluded.since, ended_at = NULL,
             emailed_at = excluded.emailed_at, announced = excluded.announced"
    )
    .insert()
    .await?;

    Ok(())
}

/// Removes a warning without a word, because nothing watches for its fault any more.
async fn forget(kind: &str) -> laravel::Result<()> {
    db::query!("DELETE FROM warnings WHERE kind = {kind}").delete().await?;

    Ok(())
}

/// Without a mail server nothing is sent, so an earlier failure says nothing any more.
pub async fn email_is_off() -> laravel::Result<()> {
    forget("email").await
}

/// Returns whether there was anyone to tell.
async fn email(kind: &str, message: &str, is_over: bool) -> laravel::Result<bool> {
    let mut administrators = Vec::new();
    for user in User::query().filter(User::is_admin.eq(true)).get().await? {
        // The policy decides who opens the screens, and so who is told what is on them.
        if Visitor::in_browser(Some(user.clone()))
            .can(AdminPolicy::administer, ())
            .await?
        {
            administrators.push(user);
        }
    }
    institute_brand::show_in_emails().await?;
    for administrator in &administrators {
        let reader = language::of_reader(Some(administrator)).await?;
        let (subject, message) = language::in_language_of(reader, || {
            let title = lang::get!(title(kind));
            let subject = match is_over {
                true => lang::get!("Over: :title", title = title),
                false => title,
            };
            (subject, in_readers_language(message))
        });
        laravel::mail::to(administrator.email.as_str())
            .locale(reader)
            .queue(WarningEmail {
                app: laravel::config().app.name.clone(),
                subject,
                message,
                url: route!(admin::show)?,
            })
            .await?;
    }

    Ok(!administrators.is_empty())
}

/// Notes how an attempt to send an email ended. These are shown on the screens only, because email cannot report itself.
pub async fn email_sent(succeeded: bool) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    if succeeded {
        db::query!(
            "UPDATE warnings SET message = 'An email got through.', ended_at = {now}
             WHERE kind = 'email' AND ended_at IS NULL"
        )
        .update()
        .await?;
        return Ok(());
    }

    db::query!(
        "INSERT INTO warnings AS w (kind, message, since, failures)
         VALUES ('email', '1 attempt to send an email has failed.', {now}, 1)
         ON CONFLICT (kind) DO UPDATE SET
             failures = CASE WHEN w.ended_at IS NULL THEN w.failures + 1 ELSE 1 END,
             since = CASE WHEN w.ended_at IS NULL THEN w.since ELSE excluded.since END,
             message = CASE WHEN w.ended_at IS NULL
                 THEN (w.failures + 1)::text || ' attempts to send an email have failed.'
                 ELSE excluded.message END,
             ended_at = NULL"
    )
    .insert()
    .await?;

    Ok(())
}

/// A fault as the screens show it.
#[derive(Serialize)]
pub struct Warning {
    kind: String,
    title: String,
    message: String,
    since: Timestamp,
    ended_at: Option<Timestamp>,
}

#[derive(FromRow)]
struct Shown {
    kind: String,
    message: String,
    since: Timestamp,
    ended_at: Option<Timestamp>,
}

/// The faults that go on, then those that ended in the last days.
pub async fn recent() -> laravel::Result<Vec<Warning>> {
    let after: Timestamp = laravel::now().minus(DAYS_SHOWN.days()).into();
    let mut warnings: Vec<Shown> = db::table("warnings")
        .filter(col("ended_at").is_null() | col("ended_at").gt(after))
        .order_by(col("since").desc())
        .get()
        .await?;
    warnings.sort_by_key(|warning| warning.ended_at.is_some());

    Ok(warnings
        .into_iter()
        .map(|warning| Warning {
            title: lang::get!(title(&warning.kind)),
            kind: warning.kind,
            message: in_readers_language(&warning.message),
            since: warning.since,
            ended_at: warning.ended_at,
        })
        .collect())
}

pub async fn count_open() -> laravel::Result<u64> {
    db::table("warnings").filter(col("ended_at").is_null()).count().await
}

/// Whether `health:check` ran lately. If not, the scheduler is not running, and no warning would ever show.
pub async fn is_checked() -> laravel::Result<bool> {
    let checked = db::query!("SELECT checked_at FROM monitoring WHERE checked_at IS NOT NULL")
        .select_one()
        .await?;
    let lately: Timestamp = laravel::now().minus(30.minutes()).into();

    checked.map_or(Ok(false), |row| Ok(row.try_get::<Timestamp>("checked_at")? > lately))
}

#[cfg(test)]
mod tests {
    use super::without_numbers;

    /// The checks write their messages themselves, so the test of the translations does not see them.
    #[test]
    fn every_message_of_a_warning_has_a_german_text() {
        let german: serde_json::Value = serde_json::from_str(include_str!("../../lang/de.json")).unwrap();
        for message in [
            "Only 5% of the disk is free.",
            "50% of the disk is free.",
            "The last backup failed.",
            "A backup has finished.",
            "No backup has finished yet.",
            "No backup has finished for more than 26 hours.",
            "No conversion has been waiting or running for more than 6 hours.",
            "1 conversion has not ended after more than 6 hours.",
            "2 conversions have not ended after more than 6 hours.",
            "No conversion or import has failed because of the server in the last 24 hours.",
            "1 conversion or import failed in the last 24 hours because of the server.",
            "2 conversions or imports failed in the last 24 hours because of the server.",
            "An email got through.",
            "Someone can review datasets again.",
            "The group that reviews datasets does not exist, or holds only administrators. No dataset can become public until that changes.",
            "1 attempt to send an email has failed.",
            "3 attempts to send an email have failed.",
        ] {
            let (sentence, _) = without_numbers(message);
            assert!(german.get(&sentence).is_some(), "{sentence}");
        }
        for title in [
            "The disk is nearly full",
            "Backups need attention",
            "Conversions are stuck",
            "Conversions fail",
            "Nobody can review datasets",
            "Emails cannot be sent",
            "Something needs attention",
        ] {
            assert!(german.get(title).is_some(), "{title}");
        }
    }
}
