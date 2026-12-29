//! Removes answers of charts that nobody reads, and failed work, ended invitations and requests that ended without an answer, which hold personal data that nobody needs any more.

use laravel::db::{self, col};
use laravel::feature;
use laravel::prelude::*;

use crate::models::{AccessRequest, ChartAnswer, Invitation};
use crate::services::access_requests;
use crate::settings;

/// What was removed.
pub struct Removed {
    pub failed_jobs: u64,
    pub invitations: u64,
    pub access_requests: u64,
    pub chart_answers: u64,
}

/// Removes what failed or ended longer ago than the setting `leftovers_days` says.
pub async fn remove_old() -> laravel::Result<Removed> {
    let days = feature::value(settings::leftovers_days).await?.unwrap_or_default();
    access_requests::end_old().await?;
    let before = laravel::now().minus(days.get().days());
    access_requests::forget_guests(before.clone().into()).await?;

    Ok(Removed {
        // As `queue:flush --hours` does, which cannot read a setting. The rows hold whole emails with their addresses.
        failed_jobs: db::table("failed_jobs")
            .filter(col("failed_at").lt(&before))
            .delete()
            .await?,
        invitations: Invitation::query()
            .filter(Invitation::accepted_at.lt(&before) | Invitation::expires_at.lt(&before))
            .delete()
            .await?,
        // Those that nobody answered.
        access_requests: AccessRequest::query()
            .filter(AccessRequest::ended_at.lt(&before))
            .delete()
            .await?,
        // Reading one keeps it, so no published chart that has readers loses its own.
        chart_answers: ChartAnswer::query()
            .filter(ChartAnswer::used_at.lt(&before))
            .delete()
            .await?,
    })
}
