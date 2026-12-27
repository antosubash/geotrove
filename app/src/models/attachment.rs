use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;

use crate::models::DatasetVersion;

/// A file that came with an original, such as its documentation. Whoever may download the version may download it too.
///
/// Load one with `served_or_refused` from `policies/dataset.rs`, never as a handler argument.
#[model]
pub struct Attachment {
    pub id: Uuid,
    pub version_id: Uuid,
    pub name: String,
    pub size_bytes: i64,
    /// MD5, in lower case.
    pub checksum: String,
    pub key: String,

    #[belongs_to]
    pub version: BelongsTo<DatasetVersion>,
}
