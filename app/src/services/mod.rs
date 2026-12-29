pub mod access_requests;
pub mod accounts;
pub mod ai;
pub mod asking;
pub mod catalog;
pub mod charts;
pub mod checking;
pub mod collections;
pub mod contact;
pub mod conversions;
pub mod converter;
pub mod covering;
pub mod deletions;
pub mod derived_files;
pub mod details;
pub mod drafts;
pub mod exports;
pub mod facts;
pub mod fair_queue;
pub mod features;
pub mod groups;
pub mod images;
pub mod imports;
pub mod institute_brand;
pub mod invitations;
pub mod language;
pub mod large_files;
pub mod leftovers;
pub mod lost_jobs;
pub mod map;
pub mod notices;
pub mod openings;
pub mod openness;
pub mod originals;
pub mod owners;
pub mod pictures;
pub mod places;
pub mod plain_text;
pub mod presentation_checks;
pub mod presentation_newer;
pub mod presentation_reach;
pub mod presentations;
pub mod projects;
pub mod proposals;
pub mod publishing;
pub mod questions;
pub mod reasons;
pub mod reports;
pub mod review_subjects;
pub mod reviews;
pub mod scratch;
pub mod series_styles;
pub mod shapes;
pub mod shares;
pub mod showcase;
pub mod sizes;
pub mod smtp;
pub mod stac;
pub mod storage_use;
pub mod styles;
pub mod tiles;
pub mod tokens;
pub mod turns;
pub mod uploads;
pub mod usage;
pub mod versions;
pub mod warnings;
pub mod wmts;
pub mod zenodo;
pub mod zenodo_bundle;

use sha2::{Digest, Sha256};

/// The way a checksum is written, in lower case.
pub(crate) fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The SHA-256 of a text in hexadecimal.
pub(crate) fn hex_sha256(text: &str) -> String {
    hex(Sha256::digest(text))
}
