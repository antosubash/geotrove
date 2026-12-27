//! Lets the tile crate read the map-ready copies, through the same storage settings as everything else.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use laravel::container::Inject;
use object_store::path::Path;
use object_store::{
    Attributes, CopyOptions, GetOptions, GetRange, GetResult, GetResultPayload, ListResult, MultipartUpload,
    ObjectMeta, ObjectStore, PutMultipartOptions, PutOptions, PutPayload, PutResult, Result,
};

use crate::services::large_files::LargeFiles;

/// Reads byte ranges, which is all that drawing tiles needs. Everything else is refused.
pub struct DerivedFiles {
    files: Inject<LargeFiles>,
    /// How long one range may take. The storage disk itself waits for ever once connected.
    limit: Duration,
}

impl DerivedFiles {
    pub fn new(files: Inject<LargeFiles>, limit: Duration) -> Self {
        Self { files, limit }
    }
}

impl fmt::Debug for DerivedFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DerivedFiles")
    }
}

impl fmt::Display for DerivedFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DerivedFiles")
    }
}

fn refused(operation: &str) -> object_store::Error {
    object_store::Error::NotSupported {
        source: format!("map-ready files are only read in ranges, not {operation}").into(),
    }
}

#[async_trait]
impl ObjectStore for DerivedFiles {
    /// The answer's size is where the range that was read ends: the file may be longer.
    async fn get_opts(&self, location: &Path, options: GetOptions) -> Result<GetResult> {
        let Some(GetRange::Bounded(range)) = options.range.filter(|_| !options.head) else {
            return Err(refused("whole"));
        };
        let failed = |error: Box<dyn std::error::Error + Send + Sync>| object_store::Error::Generic {
            store: "DerivedFiles",
            source: error,
        };
        let read = async {
            let body = self.files.read(location.as_ref(), range.clone()).await;
            let body = body.map_err(|error| failed(error.into()))?;
            let bytes = body.collect().await.map_err(|error| failed(error.into()))?;
            Ok::<_, object_store::Error>(bytes.into_bytes())
        };
        let bytes = tokio::time::timeout(self.limit, read)
            .await
            .map_err(|error| failed(error.into()))??;
        let range = range.start..range.start + bytes.len() as u64;

        Ok(GetResult {
            meta: ObjectMeta {
                location: location.clone(),
                last_modified: Default::default(),
                size: range.end,
                e_tag: None,
                version: None,
            },
            range,
            payload: GetResultPayload::Stream(stream::once(async { Ok(bytes) }).boxed()),
            attributes: Attributes::new(),
            extensions: Default::default(),
        })
    }

    async fn put_opts(&self, _: &Path, _: PutPayload, _: PutOptions) -> Result<PutResult> {
        Err(refused("written"))
    }

    async fn put_multipart_opts(&self, _: &Path, _: PutMultipartOptions) -> Result<Box<dyn MultipartUpload>> {
        Err(refused("written"))
    }

    fn delete_stream(&self, _: BoxStream<'static, Result<Path>>) -> BoxStream<'static, Result<Path>> {
        stream::once(async { Err(refused("deleted")) }).boxed()
    }

    fn list(&self, _: Option<&Path>) -> BoxStream<'static, Result<ObjectMeta>> {
        stream::once(async { Err(refused("listed")) }).boxed()
    }

    async fn list_with_delimiter(&self, _: Option<&Path>) -> Result<ListResult> {
        Err(refused("listed"))
    }

    async fn copy_opts(&self, _: &Path, _: &Path, _: CopyOptions) -> Result<()> {
        Err(refused("copied"))
    }
}
