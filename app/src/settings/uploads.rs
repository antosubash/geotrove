use laravel::feature;
use laravel::lang;
use serde::{Deserialize, Serialize};

use super::upload_limit;
use crate::services::large_files::{MAX_PARTS, PART_SIZE};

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
            _ => Err(lang::get!("give a number of bytes from 1 to :max", max = Self::HIGHEST)),
        }
    }
}
