//! Files of any size on the `s3` disk: uploads in parts that can stop and continue, and reads of a byte range.
//!
//! Laravel's own disk stops at about 84 GB per file and cannot continue an upload. For the rest, such as
//! deleting a file, use `storage::disk("s3")`.

use std::ops::Range;
use std::path::Path;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};

use http_body::Frame;
use laravel::axum::body::{Body, Bytes, HttpBody};
use laravel::container::singleton;
use laravel::lang;
use laravel::storage::aws_sdk_s3::error::{ProvideErrorMetadata, SdkError};
use laravel::storage::aws_sdk_s3::operation::upload_part::UploadPartError;
use laravel::storage::aws_sdk_s3::primitives::{ByteStream, Length};
use laravel::storage::aws_sdk_s3::types::{CompletedMultipartUpload, CompletedPart};
use laravel::storage::{self, S3Bucket};
use laravel::stream::{Stream, StreamExt, try_stream};
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};
use sync_wrapper::SyncWrapper;
use tokio::io::AsyncWriteExt;

use crate::services::hex;

/// The size of every part but the last.
pub const PART_SIZE: u64 = 64 * 1024 * 1024;

/// The most parts that S3 allows in one file.
pub const MAX_PARTS: u64 = 10_000;

/// How many parts a file of this size takes.
pub fn part_count(size: u64) -> u64 {
    // An empty file still needs one part.
    size.div_ceil(PART_SIZE).max(1)
}

/// The size of a part, counted from 1.
pub fn part_size(size: u64, number: u64) -> u64 {
    PART_SIZE.min(size - (number - 1) * PART_SIZE)
}

/// A stored part of an unfinished upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Counted from 1, as in S3.
    pub number: i32,
    pub size: u64,
    pub stored_at: Timestamp,
    etag: String,
}

pub struct LargeFiles {
    bucket: S3Bucket,
}

#[singleton]
async fn large_files() -> laravel::Result<LargeFiles> {
    Ok(LargeFiles {
        bucket: storage::disk("s3")?.s3_bucket().await?,
    })
}

impl LargeFiles {
    /// Starts an upload and returns its id. It takes up space until it is completed or aborted.
    pub async fn start(&self, path: &str) -> laravel::Result<String> {
        let started = self
            .bucket
            .client
            .create_multipart_upload()
            .bucket(&self.bucket.bucket)
            .key(self.bucket.key(path)?)
            .send()
            .await?;

        started
            .upload_id
            .ok_or_else(|| laravel::Error::msg("the storage started an upload without an id"))
    }

    /// The parts stored so far, by number, or `None` when the upload was completed or aborted.
    pub async fn parts(&self, path: &str, upload_id: &str) -> laravel::Result<Option<Vec<Part>>> {
        let mut pages = self
            .bucket
            .client
            .list_parts()
            .bucket(&self.bucket.bucket)
            .key(self.bucket.key(path)?)
            .upload_id(upload_id)
            .into_paginator()
            .send();

        let mut parts = Vec::new();
        while let Some(page) = pages.next().await {
            let page = match page {
                Err(error) if is_gone(&error) => return Ok(None),
                page => page?,
            };
            for part in page.parts.unwrap_or_default() {
                parts.push(Part {
                    number: part.part_number.unwrap_or_default(),
                    size: part.size.and_then(|size| u64::try_from(size).ok()).unwrap_or_default(),
                    stored_at: Timestamp::from_second(part.last_modified.map_or(0, |time| time.secs()))?,
                    etag: part.e_tag.unwrap_or_default(),
                });
            }
        }

        Ok(Some(parts))
    }

    /// Stores one part while it arrives. A part with the same number is replaced.
    ///
    /// Nothing is stored unless the body has exactly `size` bytes. Returns false when the upload was completed or
    /// aborted, and an error with status 400 when the fault lies with the body.
    pub async fn store_part(
        &self,
        path: &str,
        upload_id: &str,
        number: i32,
        size: u64,
        body: Body,
    ) -> laravel::Result<bool> {
        let broken = Arc::new(AtomicBool::new(false));
        let body = SizedBody {
            body: SyncWrapper::new(body),
            missing: size,
            broken: Arc::clone(&broken),
        };
        let sent = self
            .send_part(path, upload_id, number, size, ByteStream::from_body_1_x(body))
            .await?;

        match sent {
            Ok(_) => Ok(true),
            Err(_) if broken.load(Ordering::Relaxed) => Err(laravel::abort_with(
                400,
                lang::get!("The part broke off or does not have the announced size."),
            )),
            Err(error) if is_gone(&error) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Joins the parts into one file. The upload's id is gone afterwards.
    pub async fn complete(&self, path: &str, upload_id: &str, parts: &[Part]) -> laravel::Result<()> {
        let parts = parts
            .iter()
            .map(|part| completed_part(part.number, &part.etag))
            .collect();

        self.join(path, upload_id, parts).await
    }

    async fn join(&self, path: &str, upload_id: &str, parts: Vec<CompletedPart>) -> laravel::Result<()> {
        self.bucket
            .client
            .complete_multipart_upload()
            .bucket(&self.bucket.bucket)
            .key(self.bucket.key(path)?)
            .upload_id(upload_id)
            .multipart_upload(CompletedMultipartUpload::builder().set_parts(Some(parts)).build())
            .send()
            .await?;

        Ok(())
    }

    /// Gives up an upload and removes its parts. It succeeds when the upload is already gone.
    pub async fn abort(&self, path: &str, upload_id: &str) -> laravel::Result<()> {
        self.abort_key(&self.bucket.key(path)?, upload_id).await
    }

    /// Stores a file from the local disk, replacing any file at `path`.
    ///
    /// Only one call at a time may write to a path: it first removes what an earlier, interrupted one left.
    pub async fn store_file(&self, path: &str, file: &Path) -> laravel::Result<()> {
        self.abort_unfinished(path).await?;
        let upload_id = self.start(path).await?;

        let stored = self.store_file_parts(path, &upload_id, file).await;
        if stored.is_err()
            && let Err(error) = self.abort(path, &upload_id).await
        {
            laravel::report(error);
        }

        stored
    }

    /// The size of a stored file, or `None` when there is none.
    pub async fn size(&self, path: &str) -> laravel::Result<Option<u64>> {
        let head = self
            .bucket
            .client
            .head_object()
            .bucket(&self.bucket.bucket)
            .key(self.bucket.key(path)?)
            .send()
            .await;

        match head {
            Ok(head) => Ok(head.content_length.and_then(|size| u64::try_from(size).ok())),
            Err(error) if error.as_service_error().is_some_and(|error| error.is_not_found()) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Reads the bytes in `range`, or up to the end of a shorter file. The range must start inside the file.
    pub async fn read(&self, path: &str, range: Range<u64>) -> laravel::Result<ByteStream> {
        if range.is_empty() {
            return Ok(ByteStream::default());
        }

        let object = self
            .bucket
            .client
            .get_object()
            .bucket(&self.bucket.bucket)
            .key(self.bucket.key(path)?)
            // S3 includes the last byte, Rust does not.
            .range(format!("bytes={}-{}", range.start, range.end - 1))
            .send()
            .await?;

        Ok(object.body)
    }

    /// Reads a whole file of `size` bytes, part by part, because the storage closes long downloads.
    pub fn read_whole(&self, path: &str, size: u64) -> impl Stream<Item = laravel::Result<Bytes>> + Send {
        try_stream! {
            let mut position = 0;
            while position < size {
                let start = position;
                let mut part = self.read(path, start..size.min(start + PART_SIZE)).await?;
                while let Some(chunk) = part.next().await {
                    match chunk {
                        Ok(chunk) => {
                            position += chunk.len() as u64;
                            yield chunk;
                        }
                        // The connection broke. Ask for the rest.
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

    /// Copies a file of `size` bytes to the local disk, and gives its SHA-256 checksum.
    pub async fn fetch_file(&self, path: &str, size: u64, file: &Path) -> laravel::Result<String> {
        let mut file = tokio::fs::File::create(file).await?;
        let mut hash = Sha256::new();
        let mut stored = pin!(self.read_whole(path, size));
        while let Some(chunk) = stored.next().await {
            let chunk = chunk?;
            hash.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;

        Ok(hex(hash.finalize()))
    }

    async fn store_file_parts(&self, path: &str, upload_id: &str, file: &Path) -> laravel::Result<()> {
        let size = std::fs::metadata(file)?.len();
        let mut parts = Vec::new();

        for number in 1..=part_count(size) {
            let offset = (number - 1) * PART_SIZE;
            let length = part_size(size, number);
            let body = ByteStream::read_from()
                .path(file)
                .offset(offset)
                .length(Length::Exact(length))
                .build()
                .await?;
            let number = i32::try_from(number)?;
            let etag = self.send_part(path, upload_id, number, length, body).await??;
            parts.push(completed_part(number, &etag));
        }

        self.join(path, upload_id, parts).await
    }

    /// The outer error is a request that could not be made, the inner one the storage's answer.
    async fn send_part(
        &self,
        path: &str,
        upload_id: &str,
        number: i32,
        size: u64,
        body: ByteStream,
    ) -> laravel::Result<Result<String, SdkError<UploadPartError>>> {
        let sent = self
            .bucket
            .client
            .upload_part()
            .bucket(&self.bucket.bucket)
            .key(self.bucket.key(path)?)
            .upload_id(upload_id)
            .part_number(number)
            .content_length(i64::try_from(size)?)
            .body(body)
            .send()
            .await;

        Ok(sent.map(|part| part.e_tag.unwrap_or_default()))
    }

    /// Gives up every unfinished upload to a path, also those whose id was lost.
    pub async fn abort_unfinished(&self, path: &str) -> laravel::Result<()> {
        for upload_id in self.unfinished(path).await? {
            self.abort(path, &upload_id).await?;
        }

        Ok(())
    }

    /// The ids of all unfinished uploads to a path.
    pub async fn unfinished(&self, path: &str) -> laravel::Result<Vec<String>> {
        let key = self.bucket.key(path)?;
        let found = self.unfinished_below(&key).await?;

        // The prefix also finds longer keys.
        Ok(found
            .into_iter()
            .filter(|(found, _)| *found == key)
            .map(|(_, upload_id)| upload_id)
            .collect())
    }

    /// Removes everything below a path, unfinished uploads included. It succeeds when there is nothing.
    pub async fn remove_folder(&self, path: &str) -> laravel::Result<()> {
        // First, because an upload that is completed in between leaves a file.
        for (key, upload_id) in self.unfinished_below(&format!("{}/", self.bucket.key(path)?)).await? {
            self.abort_key(&key, &upload_id).await?;
        }

        storage::disk("s3")?.delete_directory(path).await
    }

    /// The key and the id of each unfinished upload whose key starts like this.
    async fn unfinished_below(&self, prefix: &str) -> laravel::Result<Vec<(String, String)>> {
        let mut unfinished = Vec::new();
        let (mut key_marker, mut upload_marker) = (None, None);
        loop {
            let page = self
                .bucket
                .client
                .list_multipart_uploads()
                .bucket(&self.bucket.bucket)
                .prefix(prefix)
                .set_key_marker(key_marker)
                .set_upload_id_marker(upload_marker)
                .send()
                .await?;
            for upload in page.uploads.unwrap_or_default() {
                unfinished.extend(upload.key.zip(upload.upload_id));
            }
            if page.is_truncated != Some(true) {
                break;
            }
            (key_marker, upload_marker) = (page.next_key_marker, page.next_upload_id_marker);
        }

        Ok(unfinished)
    }

    async fn abort_key(&self, key: &str, upload_id: &str) -> laravel::Result<()> {
        let aborted = self
            .bucket
            .client
            .abort_multipart_upload()
            .bucket(&self.bucket.bucket)
            .key(key)
            .upload_id(upload_id)
            .send()
            .await;

        match aborted {
            Err(error) if !is_gone(&error) => Err(error.into()),
            _ => Ok(()),
        }
    }
}

fn completed_part(number: i32, etag: &str) -> CompletedPart {
    CompletedPart::builder().part_number(number).e_tag(etag).build()
}

fn is_gone(error: &impl ProvideErrorMetadata) -> bool {
    error.code() == Some("NoSuchUpload")
}

/// A request's body that fails unless it has exactly the announced size.
struct SizedBody {
    // The SDK wants a body that threads can share; this one is only ever read by one at a time.
    body: SyncWrapper<Body>,
    missing: u64,
    /// Set when reading failed, to tell a broken request from a storage that failed.
    broken: Arc<AtomicBool>,
}

impl HttpBody for SizedBody {
    type Data = Bytes;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let frame = ready!(Pin::new(self.body.get_mut()).poll_frame(context));

        let checked = match frame {
            Some(Ok(frame)) => {
                let length = frame.data_ref().map_or(0, |data| data.len() as u64);
                match self.missing.checked_sub(length) {
                    Some(missing) => {
                        self.missing = missing;
                        Some(Ok(frame))
                    }
                    None => Some(Err("the part is longer than announced".into())),
                }
            }
            Some(Err(error)) => Some(Err(error.into())),
            None if self.missing > 0 => Some(Err("the part ended early".into())),
            None => None,
        };
        if let Some(Err(_)) = &checked {
            self.broken.store(true, Ordering::Relaxed);
        }

        Poll::Ready(checked)
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(self.missing)
    }
}
