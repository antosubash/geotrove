//! Files of any size on the `s3` disk: uploads in parts that can stop and continue, and reads of a byte range.
//!
//! Laravel's own disk stops at about 84 GB per file and cannot continue an upload. For the rest, such as
//! deleting a file, use `storage::disk("s3")`.

use std::ops::Range;
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use http_body::Frame;
use laravel::axum::body::{Body, Bytes, HttpBody};
use laravel::container::singleton;
use laravel::storage::aws_sdk_s3::error::ProvideErrorMetadata;
use laravel::storage::aws_sdk_s3::primitives::{ByteStream, Length};
use laravel::storage::aws_sdk_s3::types::{CompletedMultipartUpload, CompletedPart};
use laravel::storage::{self, S3Bucket};
use sync_wrapper::SyncWrapper;

/// The size of every part but the last.
pub const PART_SIZE: u64 = 64 * 1024 * 1024;

/// The most parts that S3 allows in one file.
pub const MAX_PARTS: u64 = 10_000;

/// A stored part of an unfinished upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Counted from 1, as in S3.
    pub number: i32,
    pub size: u64,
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
                    etag: part.e_tag.unwrap_or_default(),
                });
            }
        }

        Ok(Some(parts))
    }

    /// Stores one part while it arrives. A part with the same number is replaced.
    ///
    /// Nothing is stored unless the body has exactly `size` bytes.
    pub async fn store_part(
        &self,
        path: &str,
        upload_id: &str,
        number: i32,
        size: u64,
        body: Body,
    ) -> laravel::Result<()> {
        let body = SizedBody {
            body: SyncWrapper::new(body),
            missing: size,
        };
        self.send_part(path, upload_id, number, size, ByteStream::from_body_1_x(body))
            .await?;

        Ok(())
    }

    /// Joins the parts into one file. The upload's id is gone afterwards.
    pub async fn complete(&self, path: &str, upload_id: &str, parts: &[Part]) -> laravel::Result<()> {
        let parts = parts
            .iter()
            .map(|part| {
                CompletedPart::builder()
                    .part_number(part.number)
                    .e_tag(&part.etag)
                    .build()
            })
            .collect();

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

    async fn store_file_parts(&self, path: &str, upload_id: &str, file: &Path) -> laravel::Result<()> {
        let size = std::fs::metadata(file)?.len();
        let mut parts = Vec::new();

        // An empty file still needs one part.
        for index in 0..size.div_ceil(PART_SIZE).max(1) {
            let offset = index * PART_SIZE;
            let length = PART_SIZE.min(size - offset);
            let body = ByteStream::read_from()
                .path(file)
                .offset(offset)
                .length(Length::Exact(length))
                .build()
                .await?;
            let number = i32::try_from(index + 1)?;
            let etag = self.send_part(path, upload_id, number, length, body).await?;
            parts.push(Part {
                number,
                size: length,
                etag,
            });
        }

        self.complete(path, upload_id, &parts).await
    }

    async fn send_part(
        &self,
        path: &str,
        upload_id: &str,
        number: i32,
        size: u64,
        body: ByteStream,
    ) -> laravel::Result<String> {
        let stored = self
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
            .await?;

        Ok(stored.e_tag.unwrap_or_default())
    }

    async fn abort_unfinished(&self, path: &str) -> laravel::Result<()> {
        let key = self.bucket.key(path)?;
        let mut unfinished = Vec::new();
        let (mut key_marker, mut upload_marker) = (None, None);
        loop {
            let page = self
                .bucket
                .client
                .list_multipart_uploads()
                .bucket(&self.bucket.bucket)
                .prefix(&key)
                .set_key_marker(key_marker)
                .set_upload_id_marker(upload_marker)
                .send()
                .await?;
            for upload in page.uploads.unwrap_or_default() {
                // The prefix also finds longer keys.
                if upload.key.as_deref() == Some(key.as_str()) {
                    unfinished.extend(upload.upload_id);
                }
            }
            if page.is_truncated != Some(true) {
                break;
            }
            (key_marker, upload_marker) = (page.next_key_marker, page.next_upload_id_marker);
        }

        for upload_id in unfinished {
            self.abort_key(&key, &upload_id).await?;
        }

        Ok(())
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

fn is_gone(error: &impl ProvideErrorMetadata) -> bool {
    error.code() == Some("NoSuchUpload")
}

/// A request's body that fails unless it has exactly the announced size.
struct SizedBody {
    // The SDK wants a body that threads can share; this one is only ever read by one at a time.
    body: SyncWrapper<Body>,
    missing: u64,
}

impl HttpBody for SizedBody {
    type Data = Bytes;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let frame = ready!(Pin::new(self.body.get_mut()).poll_frame(context));

        Poll::Ready(match frame {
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
        })
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(self.missing)
    }
}
