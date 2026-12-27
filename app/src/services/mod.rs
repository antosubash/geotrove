pub mod accounts;
pub mod catalog;
pub mod collections;
pub mod conversions;
pub mod deletions;
pub mod derived_files;
pub mod details;
pub mod images;
pub mod imports;
pub mod invitations;
pub mod large_files;
pub mod lost_jobs;
pub mod map;
pub mod openness;
pub mod plain_text;
pub mod projects;
pub mod questions;
pub mod scratch;
pub mod sizes;
pub mod smtp;
pub mod storage_use;
pub mod styles;
pub mod tiles;
pub mod tokens;
pub mod uploads;
pub mod zenodo;

use sha2::{Digest, Sha256};

/// The SHA-256 of a text in hexadecimal.
pub(crate) fn hex_sha256(text: &str) -> String {
    Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect()
}
