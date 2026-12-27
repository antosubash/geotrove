//! What an administrator can change while the system runs. Each setting is an application-wide feature flag of
//! Laravel: it is stored in the database, and every request and job reads it again.
//!
//! The function of a setting gives its default. Laravel stores the default when the setting is first read, so a new
//! default does not reach a system that is already in use. If a stored value no longer fits its type, Laravel goes
//! back to the default. So when a type changes, convert the stored values in a migration.

use std::num::NonZeroU64;

use laravel::feature::{self, flag};
use serde::{Deserialize, Serialize};

use crate::services::large_files::{MAX_PARTS, PART_SIZE};

/// What `settings:list` says about each setting.
pub fn describe(name: &str) -> Option<&'static str> {
    Some(match name {
        "open_registration" => {
            "Whether anyone may create an account (true), or only people with an invitation or an institute account (false)"
        }
        "upload_limit" => "The largest file people may upload, in bytes",
        "conversion_space" => {
            "How many bytes conversions may take on the disk together; a file needs several times its own size. \
             Not set: the whole disk"
        }
        _ => return None,
    })
}

#[flag]
pub fn open_registration() -> bool {
    true
}

#[flag]
pub fn upload_limit() -> Option<UploadLimit> {
    Some(UploadLimit::default())
}

#[flag]
pub fn conversion_space() -> Option<NonZeroU64> {
    None
}

/// The largest file, in bytes, that people may upload. No other place holds this number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct UploadLimit(u64);

impl UploadLimit {
    /// The largest limit that can work: S3 takes no more parts than this.
    const HIGHEST: u64 = MAX_PARTS * PART_SIZE;

    pub async fn current() -> laravel::Result<Self> {
        Ok(feature::value(upload_limit).await?.unwrap_or_default())
    }

    pub fn bytes(self) -> u64 {
        self.0
    }
}

impl Default for UploadLimit {
    fn default() -> Self {
        Self(1_000_000_000)
    }
}

impl TryFrom<u64> for UploadLimit {
    type Error = String;

    fn try_from(bytes: u64) -> Result<Self, String> {
        match bytes {
            1..=Self::HIGHEST => Ok(Self(bytes)),
            _ => Err(format!("give a number of bytes from 1 to {}", Self::HIGHEST)),
        }
    }
}
