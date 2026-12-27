use std::ops::Range;

use http_range_header::{RangeUnsatisfiableError, parse_range_header};
use laravel::auth::Auth;
use laravel::axum::body::Bytes;
use laravel::axum::http::{Method, header};
use laravel::container::Inject;
use laravel::http::{Download, Response};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::{Stream, try_stream};

use crate::models::{AccessLog, Action, DatasetVersion, Status, User};
use crate::services::large_files::{LargeFiles, PART_SIZE};

/// Sends the original, or the part of it that the browser still misses.
pub async fn show(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let version = DatasetVersion::visible_or_404(&auth, id).await?;
    let user_id = auth.id().await?.ok_or_else(|| laravel::abort(404))?;
    if version.status != Status::Ready {
        return Err(laravel::abort_with(409, "This dataset is not ready yet."));
    }
    let size = files
        .size(&version.original_key)
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("the original of version {id} is missing in storage")))?;

    // A version never changes once it is ready, so its id stands for the exact bytes.
    let etag = format!("\"{id}\"");
    let is_head = request.method() == Method::HEAD;
    let same_file = request.header(header::IF_RANGE).is_none_or(|tag| tag == etag);
    let asked = request.header(header::RANGE).filter(|_| same_file && !is_head);

    let (status, range) = match asked.map_or(Asked::Everything, |range| Asked::parse(range, size)) {
        Asked::Everything => (200, 0..size),
        Asked::Piece(range) => (206, range),
        Asked::Nothing => {
            return Ok(Response::new("")
                .with_status(416)
                .with_header(header::CONTENT_RANGE, format!("bytes */{size}")));
        }
    };

    if !is_head {
        create!(AccessLog {
            user_id: user_id,
            dataset_id: version.dataset_id,
            version_id: version.id,
            action: Action::Download,
            bytes_from: Some(i64::try_from(range.start)?),
        })
        .await?;
    }

    let name = version.original_name.clone();
    let response = Response::new(Download::try_stream(
        name,
        original(files, version, user_id, range.clone()),
    ))
    .with_status(status)
    .with_header(header::CONTENT_LENGTH, range.end - range.start)
    .with_header(header::ACCEPT_RANGES, "bytes")
    .with_header(header::ETAG, etag)
    // A proxy that collects the file for a slow reader would run ahead of the access checks.
    .with_header("x-accel-buffering", "no");

    Ok(if status == 206 {
        let last = range.end - 1;
        response.with_header(header::CONTENT_RANGE, format!("bytes {}-{last}/{size}", range.start))
    } else {
        response
    })
}

/// Reads the original part by part, and checks access before each one.
fn original(
    files: Inject<LargeFiles>,
    version: DatasetVersion,
    user_id: u64,
    range: Range<u64>,
) -> impl Stream<Item = laravel::Result<Bytes>> + Send + 'static {
    try_stream! {
        let mut position = range.start;
        while position < range.end {
            DatasetVersion::still_visible_or_404(user_id, version.id).await?;

            let start = position;
            let end = range.end.min(start + PART_SIZE);
            let mut part = files.read(&version.original_key, start..end).await?;
            while let Some(chunk) = part.next().await {
                match chunk {
                    Ok(chunk) => {
                        position += chunk.len() as u64;
                        yield chunk;
                    }
                    // Storage may close a connection that a slow reader keeps open for long. Ask for the rest.
                    Err(_) if position > start => break,
                    Err(error) => Err(error)?,
                }
            }

            if position == start {
                Err(laravel::Error::msg("the storage sent nothing"))?;
            }
        }
    }
}

/// What a `Range` header asks for.
enum Asked {
    Everything,
    Piece(Range<u64>),
    Nothing,
}

impl Asked {
    /// A malformed header, or one with several ranges, gets the whole file, as the standard allows.
    fn parse(header: &str, size: u64) -> Self {
        let Ok(parsed) = parse_range_header(header) else {
            return Self::Everything;
        };
        if parsed.ranges.len() != 1 || size == 0 {
            return Self::Everything;
        }

        match parsed.validate(size).as_deref() {
            Ok([range]) => Self::Piece(*range.start()..*range.end() + 1),
            // The last 100 bytes of a file with 50 are all of them.
            Err(RangeUnsatisfiableError::FileSuffixOutOfBounds) => Self::Piece(0..size),
            _ => Self::Nothing,
        }
    }
}
