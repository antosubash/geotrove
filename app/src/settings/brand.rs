//! What an institute shows of itself beside the logo of Geotrove.

use laravel::lang;
use serde::{Deserialize, Serialize};

/// The institute's own name. It stands on every page and in every email, so it is one short line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct InstituteName(String);

impl InstituteName {
    const LONGEST: usize = 100;

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InstituteName {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > Self::LONGEST || name.chars().any(char::is_control) {
            return Err(lang::get!(
                "give a name of 1 to :max characters on one line",
                max = Self::LONGEST
            ));
        }

        Ok(Self(name.to_owned()))
    }
}

/// Which picture is the institute's logo. Every page reads this, so the picture itself is in a table of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstituteLogo {
    /// SHA-256 of the PNG.
    pub hash: String,
    pub width: u32,
    pub height: u32,
}
