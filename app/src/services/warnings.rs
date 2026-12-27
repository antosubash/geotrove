//! What administrators are warned about: faults that nobody would otherwise see without reading logs.
//!
//! Each kind has one row in `warnings`, so one fault gives one warning, however often it is found. `health:check` looks
//! for them, except for failed emails, which the mailer notes as they happen. Nothing here names a dataset or a file.

use laravel::db::{self, FromRow, col};
use laravel::feature;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::http::handlers::admin;
use crate::mail::WarningEmail;
use crate::models::{DatasetVersion, Status, User};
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
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Disk => "disk",
            Kind::Backup => "backup",
            Kind::ConversionsStuck => "conversions_stuck",
            Kind::ConversionsFailed => "conversions_failed",
        }
    }
}

fn title(kind: &str) -> &'static str {
    match kind {
        "disk" => "The disk is nearly full",
        "backup" => "Backups need attention",
        "conversions_stuck" => "Conversions are stuck",
        "conversions_failed" => "Conversions fail",
        "email" => "Emails cannot be sent",
        _ => "Something needs attention",
    }
}

#[derive(FromRow)]
struct Row {
    message: String,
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

async fn disk(scratch: &Scratch) -> laravel::Result<Option<String>> {
    let Some(least) = feature::value(settings::disk_warning).await? else {
        return Ok(None);
    };
    let free = scratch.free_percent()?;

    Ok((free < i64::from(least.get())).then(|| format!("Only {free}% of the disk is free.")))
}

#[derive(FromRow)]
struct Backups {
    installed_at: Timestamp,
    backup_succeeded_at: Option<Timestamp>,
    backup_failed_at: Option<Timestamp>,
}

async fn backup() -> laravel::Result<Option<String>> {
    let backups: Option<Backups> = db::table("monitoring").first().await?;
    let Some(backups) = backups else {
        return Ok(None);
    };
    if backups.backup_failed_at > backups.backup_succeeded_at {
        return Ok(Some("The last backup failed.".to_owned()));
    }
    let Some(most) = feature::value(settings::backup_warning).await? else {
        return Ok(None);
    };
    // A new system has this long to make its first one.
    let last = backups.backup_succeeded_at.unwrap_or(backups.installed_at);
    let is_late = last < Timestamp::from(laravel::now().minus(most.get().hours()));

    Ok(is_late.then(|| match backups.backup_succeeded_at {
        Some(_) => format!("No backup has finished for more than {} hours.", most.get()),
        None => "No backup has finished yet.".to_owned(),
    }))
}

async fn stuck_conversions() -> laravel::Result<Option<String>> {
    let Some(most) = feature::value(settings::conversion_warning).await? else {
        return Ok(None);
    };
    let before: Timestamp = laravel::now().minus(most.get().hours()).into();
    let count = DatasetVersion::query()
        .filter(DatasetVersion::status.eq(Status::Converting) & DatasetVersion::updated_at.lt(before))
        .count()
        .await?;

    Ok((count > 0).then(|| {
        let what = if count == 1 {
            "conversion has"
        } else {
            "conversions have"
        };
        format!("{count} {what} not ended after more than {} hours.", most.get())
    }))
}

/// Only those without a reason: where there is one, the file is to blame and its owner reads why.
async fn failed_conversions() -> laravel::Result<Option<String>> {
    let after: Timestamp = laravel::now().minus(HOURS_A_FAILURE_COUNTS.hours()).into();
    let count = DatasetVersion::query()
        .filter(
            DatasetVersion::status.eq(Status::Failed)
                & DatasetVersion::failure_reason.is_null()
                & DatasetVersion::updated_at.gt(after),
        )
        .count()
        .await?;

    Ok((count > 0).then(|| {
        let what = if count == 1 {
            "conversion or import"
        } else {
            "conversions or imports"
        };
        format!("{count} {what} failed in the last {HOURS_A_FAILURE_COUNTS} hours because of the server.")
    }))
}

/// Stores what a check found, and emails the administrators when that is news.
async fn note(kind: Kind, fault: Option<String>) -> laravel::Result<()> {
    let name = kind.name();
    let row: Option<Row> = db::table("warnings").filter(col("kind").eq(name)).first().await?;
    let now: Timestamp = laravel::now().into();
    let is_open = row.as_ref().is_some_and(|row| row.ended_at.is_none());
    let mut emailed_at = row.as_ref().and_then(|row| row.emailed_at);
    let mut announced = row.as_ref().is_some_and(|row| row.announced);

    let Some(message) = fault else {
        let Some(row) = row.filter(|_| is_open) else {
            return Ok(());
        };
        if announced {
            email(name, &row.message, true).await?;
        }
        db::query!("UPDATE warnings SET ended_at = {now}, announced = false WHERE kind = {name}")
            .update()
            .await?;
        return Ok(());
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

/// Returns whether there was anyone to tell.
async fn email(kind: &str, message: &str, is_over: bool) -> laravel::Result<bool> {
    let administrators = User::query()
        .filter(User::is_admin.eq(true) & User::disabled_at.is_null() & User::email_verified_at.is_not_null())
        .get()
        .await?;
    let subject = match is_over {
        true => format!("Over: {}", title(kind)),
        false => title(kind).to_owned(),
    };
    for administrator in &administrators {
        laravel::mail::to(administrator.email.as_str())
            .queue(WarningEmail {
                app: laravel::config().app.name.clone(),
                subject: subject.clone(),
                message: message.to_owned(),
                is_over,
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
        db::query!("UPDATE warnings SET ended_at = {now} WHERE kind = 'email' AND ended_at IS NULL")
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
    title: &'static str,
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
            title: title(&warning.kind),
            kind: warning.kind,
            message: warning.message,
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
