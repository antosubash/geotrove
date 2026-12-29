//! Hands a job to the converter and waits for its answer. The build plan lists the files that both write.

use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::Value;

use crate::services::scratch::{Attempt, Scratch, Space};

pub enum Ended {
    /// What the converter says about its output, which nothing changes any more.
    Converted(Value),
    /// The files are to blame, for this reason.
    Refused(String),
    /// A table of which no two columns made points, for this reason. These are its columns.
    Unplaced(String, Vec<String>),
    TooLong,
    /// The converter did not take the job, which says nothing about the files.
    Absent,
    /// The output needs more space than there is.
    NoSpace(Space),
}

#[derive(Deserialize)]
struct Size {
    bytes: u64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    Converted {
        meta: Value,
    },
    Refused {
        reason: String,
        columns: Option<Vec<String>>,
    },
}

/// Runs a job whose files are in `source/` already and take `source_bytes`. `announced` learns how much space the output
/// needs, before it is set aside. An error is about this server, and the job may be tried again.
pub async fn run(
    scratch: &Scratch,
    attempt: Attempt,
    order: &Value,
    source_bytes: i64,
    end: Timestamp,
    announced: impl AsyncFnOnce(i64) -> laravel::Result<()>,
) -> laravel::Result<Ended> {
    scratch.write(attempt, "job.json", &order.to_string())?;

    if !scratch
        .wait_for(attempt, &["work", "stopped"], laravel::now().plus(5.minutes()).into())
        .await
    {
        return Ok(Ended::Absent);
    }
    if !scratch
        .wait_for(attempt, &["unpack.json", "size.json", "stopped"], end)
        .await
    {
        return Ok(Ended::TooLong);
    }
    // The file of an archive is unpacked first, because only then can anything be said about its map.
    if let Some(Size { bytes }) = scratch.read(attempt, "unpack.json")? {
        let unpacked = i64::try_from(bytes).unwrap_or(i64::MAX);
        let space = scratch
            .reserve_at_least(attempt, source_bytes.saturating_add(unpacked))
            .await?;
        if space != Space::Reserved {
            // So that the next try waits for the space before it fetches the file again.
            announced(unpacked).await?;
            return Ok(Ended::NoSpace(space));
        }
        scratch.write(attempt, "unpack-go", "")?;
        if !scratch.wait_for(attempt, &["size.json", "stopped"], end).await {
            return Ok(Ended::TooLong);
        }
    }
    if let Some(Size { bytes }) = scratch.read(attempt, "size.json")? {
        // The result and the temporary files together needed up to 1.73 times the announced size.
        let needed = i64::try_from(bytes.saturating_mul(2)).unwrap_or(i64::MAX);
        announced(needed).await?;
        let space = scratch
            .reserve_more(attempt, source_bytes.saturating_add(needed))
            .await?;
        if space != Space::Reserved {
            return Ok(Ended::NoSpace(space));
        }
        scratch.write(attempt, "go", "")?;
    }

    // After `stopped`, nothing changes the output any more.
    if !scratch.wait_for(attempt, &["stopped"], end).await {
        return Ok(Ended::TooLong);
    }
    match scratch.read(attempt, "result.json")? {
        Some(Answer::Converted { meta }) => Ok(Ended::Converted(meta)),
        Some(Answer::Refused {
            reason,
            columns: Some(columns),
        }) => Ok(Ended::Unplaced(reason, columns)),
        Some(Answer::Refused { reason, columns: None }) => Ok(Ended::Refused(reason)),
        None => Err(laravel::Error::msg("the converter stopped without a result")),
    }
}
