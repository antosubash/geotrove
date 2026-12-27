use laravel::model::model;
use laravel::str::Uuid;

/// Where the files of a version come from. The row goes away once they have all arrived.
#[model]
pub struct ZenodoImport {
    #[key]
    pub version_id: Uuid,
    pub record_id: i64,
    /// Of the original, as MD5 in lower case.
    pub checksum: String,
}
