use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

/// Where the files of a version come from. The row goes away once they have all arrived.
#[model]
pub struct ZenodoImport {
    #[key]
    pub version_id: Uuid,
    pub record_id: i64,
    /// Of the original, as MD5 in lower case. Empty when the original is made from `parts`.
    pub checksum: String,
    /// The files that are zipped into the original.
    pub parts: Option<Value>,
    /// Set once the files of a failed import are gone for good.
    pub files_removed_at: Option<Timestamp>,
}
