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

use crate::models::{AccessLog, Action, Attachment, DatasetVersion, User};
use crate::policies::Visitor;
use crate::services::large_files::{LargeFiles, PART_SIZE};
use crate::services::{groups, usage};

/// Sends the original, or the part of it that the browser still misses.
pub async fn show(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let version = DatasetVersion::served_or_refused(&auth, id).await?;
    let (key, name) = (version.original_key.clone(), version.original_name.clone());

    send(&auth, version, None, key, name, files, &request).await
}

/// The same for a file that came with the original.
pub async fn attachment(
    auth: Auth<User>,
    Params(id): Params<Uuid>,
    files: Inject<LargeFiles>,
    request: Request,
) -> laravel::Result<Response> {
    let (attachment, version) = Attachment::served_or_refused(&auth, id).await?;
    let Attachment { key, name, .. } = attachment;

    send(&auth, version, Some(id), key, name, files, &request).await
}

/// Sends a file of a version that this person may see: an attachment, or else the original.
async fn send(
    auth: &Auth<User>,
    version: DatasetVersion,
    attachment_id: Option<Uuid>,
    key: String,
    name: String,
    files: Inject<LargeFiles>,
    request: &Request,
) -> laravel::Result<Response> {
    let id = attachment_id.unwrap_or(version.id);
    let visitor = Visitor::of(auth).await?;
    // The log names no guest, and nobody whose address is not confirmed.
    let user_id = visitor.account().map(|user| user.id);
    let size = files
        .size(&key)
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("the file {id} is missing in storage")))?;

    // A version never changes once it is ready, and neither do its attachments, so the id stands for the exact bytes.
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
            attachment_id: attachment_id,
            action: Action::Download,
            bytes_from: Some(i64::try_from(range.start)?),
            through: visitor.through().way(),
            token_id: visitor.token_id(),
            details: groups::way_in(&visitor, version.dataset_id).await?,
            robot: usage::by_robot(),
        })
        .await?;
    }

    let response = Response::new(Download::try_stream(
        name,
        contents(files, version.id, key, visitor, range.clone()),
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

/// Reads the file part by part, and checks access before each one.
fn contents(
    files: Inject<LargeFiles>,
    version_id: Uuid,
    key: String,
    visitor: Visitor,
    range: Range<u64>,
) -> impl Stream<Item = laravel::Result<Bytes>> + Send + 'static {
    try_stream! {
        let mut position = range.start;
        while position < range.end {
            DatasetVersion::still_served(&visitor, version_id).await?;

            let start = position;
            let end = range.end.min(start + PART_SIZE);
            let mut part = files.read(&key, start..end).await?;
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
