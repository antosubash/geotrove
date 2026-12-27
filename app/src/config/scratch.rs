use std::path::PathBuf;

use laravel::config::Section;

/// The disk that the app shares with the converter.
#[derive(Clone, Section)]
pub struct Scratch {
    /// A path that does not start with `/` begins in the folder in which the app runs.
    #[env("SCRATCH_DIR", default = "/scratch")]
    pub folder: PathBuf,
}
