use laravel::lang;
use serde::{Deserialize, Serialize};

/// How long to keep something, in days. Ten years at most, so that it can be taken from the current time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct Days(u16);

impl Days {
    const MOST: u16 = 3650;

    pub fn get(self) -> i64 {
        self.0.into()
    }
}

impl Default for Days {
    fn default() -> Self {
        Self(30)
    }
}

impl TryFrom<u64> for Days {
    type Error = String;

    fn try_from(days: u64) -> Result<Self, String> {
        match u16::try_from(days) {
            Ok(days @ 1..=Self::MOST) => Ok(Self(days)),
            _ => Err(lang::get!("give a number of days from 1 to :max", max = Self::MOST)),
        }
    }
}
