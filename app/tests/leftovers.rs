//! Failed work and ended invitations hold personal data, so they do not stay for good.

mod support;

use app::models::Invitation;
use app::settings;
use laravel::db::{self, col, values};
use laravel::feature;
use laravel::model::create;
use laravel::testing::prelude::*;
use support::in_days;

/// Work that failed this many days ago.
async fn failed(name: &str, days: i64) -> laravel::Result<()> {
    db::table("failed_jobs")
        .insert(values! {
            "job_id": name,
            "connection": "database",
            "queue": "default",
            "payload": "{\"to\": \"ada@example.org\"}",
            "error": "The mail server refused it.",
            "failed_at": in_days(-days),
        })
        .await?;

    Ok(())
}

/// An invitation whose link stops working in `expires` days, used `used` days ago.
async fn invited(name: &str, expires: i64, used: Option<i64>) -> laravel::Result<()> {
    create!(Invitation {
        email: format!("{name}@example.org"),
        token_hash: name,
        expires_at: in_days(expires).expect("a time"),
        accepted_at: used.and_then(|days| in_days(-days)),
    })
    .await?;

    Ok(())
}

async fn left() -> laravel::Result<(Vec<String>, Vec<String>)> {
    let failed = db::table("failed_jobs")
        .order_by(col("job_id").asc())
        .pluck("job_id")
        .await?;
    let invitations = Invitation::query()
        .order_by(Invitation::email.asc())
        .get()
        .await?
        .into_iter()
        .map(|invitation| invitation.token_hash)
        .collect();

    Ok((failed, invitations))
}

#[laravel::test]
async fn failed_work_and_ended_invitations_go_after_the_days_in_the_setting(app: Application) -> laravel::Result<()> {
    failed("new", 29).await?;
    failed("old", 31).await?;
    invited("open", 1, None).await?;
    invited("ran-out", -29, None).await?;
    invited("ran-out-long-ago", -31, None).await?;
    invited("used", -20, Some(29)).await?;
    invited("used-long-ago", -20, Some(31)).await?;

    app.command("leftovers:clean").await.assert_successful();
    let (failed_work, invitations) = left().await?;
    assert_eq!(failed_work, ["new"]);
    assert_eq!(invitations, ["open", "ran-out", "used"]);

    app.command("settings:set leftovers_days 10").await.assert_successful();
    app.command("leftovers:clean").await.assert_successful();
    let (failed_work, invitations) = left().await?;
    assert!(failed_work.is_empty());
    assert_eq!(invitations, ["open"]);

    Ok(())
}

/// A time that is not set must not mean that everything goes, or that nothing ever does.
#[laravel::test]
async fn without_a_value_the_default_counts(app: Application) -> laravel::Result<()> {
    feature::deactivate(settings::leftovers_days).await?;
    failed("new", 29).await?;
    failed("old", 31).await?;

    app.command("leftovers:clean").await.assert_successful();

    assert_eq!(left().await?.0, ["new"]);

    Ok(())
}
