use std::str::FromStr;

use laravel::config::{Env, Section};

use crate::services::large_files::{MAX_PARTS, PART_SIZE};

/// The largest limit that can work: S3 takes no more parts than this.
const HIGHEST_LIMIT: u64 = MAX_PARTS * PART_SIZE;

#[derive(Clone, Section)]
pub struct Uploads {
    /// The largest file, in bytes, that people may upload. No other place holds this number.
    #[env(with = limit_from_env, default = 1_000_000_000)]
    pub max_bytes: u64,
}

fn limit_from_env(env: &Env) -> Option<u64> {
    env.get("UPLOAD_MAX_BYTES").map(|Limit(bytes)| bytes)
}

struct Limit(u64);

impl FromStr for Limit {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text.parse() {
            Ok(bytes @ 1..=HIGHEST_LIMIT) => Ok(Self(bytes)),
            _ => Err(format!("give a number of bytes from 1 to {HIGHEST_LIMIT}")),
        }
    }
}

impl Uploads {
    /// The limit as people read it, such as "1 GB". It never promises more than the limit allows.
    pub fn max_size(&self) -> String {
        readable_size(self.max_bytes)
    }
}

/// A number of bytes as people read it, such as "1.2 MB".
pub fn readable_size(bytes: u64) -> String {
    let (unit, name) = match bytes {
        1_000_000_000.. => (1_000_000_000, "GB"),
        1_000_000.. => (1_000_000, "MB"),
        1_000.. => (1_000, "KB"),
        _ => return format!("{bytes} bytes"),
    };

    // Rounded down to one digit after the point.
    match (bytes / unit, bytes % unit / (unit / 10)) {
        (whole, 0) => format!("{whole} {name}"),
        (whole, tenths) => format!("{whole}.{tenths} {name}"),
    }
}
