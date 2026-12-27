//! Console commands and the schedule.

use laravel::console::{Console, command};
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};

use crate::services::large_files::LargeFiles;
use crate::services::uploads;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("uploads:clean").daily().without_overlapping();
}

/// Remove uploads that have received nothing for 7 days.
#[command("uploads:clean")]
pub async fn clean_uploads(files: Inject<LargeFiles>, console: &mut Console) -> laravel::Result<()> {
    let removed = uploads::give_up_abandoned(&files, laravel::now().minus(7.days()).into()).await?;
    console.success(format!("Unfinished uploads removed: {removed}."));

    Ok(())
}
