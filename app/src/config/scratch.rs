use std::path::PathBuf;

use laravel::config::Section;

/// The disk that the app shares with the converter.
#[derive(Clone, Section)]
pub struct Scratch {
    /// A path that does not start with `/` begins in the folder in which the app runs.
    #[env("SCRATCH_DIR", default = "/scratch")]
    pub folder: PathBuf,
    /// How many bytes conversions may take there together. Without it, the size of the disk counts.
    #[env("SCRATCH_MAX_BYTES")]
    pub max_bytes: Option<u64>,
}
