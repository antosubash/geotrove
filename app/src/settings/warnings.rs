use laravel::lang;
use serde::{Deserialize, Serialize};

/// A share of the disk that is free, in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct FreePercent(pub(super) u8);

impl FreePercent {
    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u64> for FreePercent {
    type Error = String;

    fn try_from(percent: u64) -> Result<Self, String> {
        match u8::try_from(percent) {
            Ok(percent @ 1..=99) => Ok(Self(percent)),
            _ => Err(lang::get!("give a number of percent from 1 to 99")),
        }
    }
}

/// A time to wait, in hours. Ten years at most, so that it can be taken from the current time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct Hours(pub(super) u32);

impl Hours {
    const MOST: u32 = 87_600;

    pub fn get(self) -> i64 {
        self.0.into()
    }
}

impl TryFrom<u64> for Hours {
    type Error = String;

    fn try_from(hours: u64) -> Result<Self, String> {
        match u32::try_from(hours) {
            Ok(hours @ 1..=Self::MOST) => Ok(Self(hours)),
            _ => Err(lang::get!("give a number of hours from 1 to :max", max = Self::MOST)),
        }
    }
}
