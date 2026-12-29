use laravel::lang;
use serde::{Deserialize, Serialize};

/// How long one query of a search by a shape may run. A search holds a database connection for that long, so it is short.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct SearchSeconds(u8);

impl SearchSeconds {
    const MOST: u8 = 60;

    pub fn get(self) -> u64 {
        self.0.into()
    }
}

impl Default for SearchSeconds {
    fn default() -> Self {
        Self(5)
    }
}

impl TryFrom<u64> for SearchSeconds {
    type Error = String;

    fn try_from(seconds: u64) -> Result<Self, String> {
        match u8::try_from(seconds) {
            Ok(seconds @ 1..=Self::MOST) => Ok(Self(seconds)),
            _ => Err(lang::get!("give a number of seconds from 1 to :max", max = Self::MOST)),
        }
    }
}
