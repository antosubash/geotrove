//! Console commands and the schedule.

use laravel::console::{Console, command};
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};

use crate::services::large_files::LargeFiles;
use crate::services::scratch::Scratch;
use crate::services::{conversions, uploads};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("uploads:clean").daily().without_overlapping();
    schedule.command("conversions:clean").hourly().without_overlapping();
}

/// Remove uploads that have received nothing for 7 days.
#[command("uploads:clean")]
pub async fn clean_uploads(files: Inject<LargeFiles>, console: &mut Console) -> laravel::Result<()> {
    let removed = uploads::give_up_abandoned(&files, laravel::now().minus(7.days()).into()).await?;
    console.success(format!("Unfinished uploads removed: {removed}."));

    Ok(())
}

/// Send lost conversions again and remove what they left on the scratch disk.
#[command("conversions:clean")]
pub async fn clean_conversions(scratch: Inject<Scratch>, console: &mut Console) -> laravel::Result<()> {
    // First, because it also works while the converter does not answer.
    let sent = conversions::send_again().await?;
    let removed = conversions::remove_leftovers(&scratch).await?;
    console.success(format!("Conversions sent again: {sent}, cleaned up: {removed}."));

    Ok(())
}
