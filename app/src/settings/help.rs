use laravel::lang;
use serde::{Deserialize, Serialize};

/// The institute's own words on whom to ask. The page shows them as text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct HelpContact(String);

impl HelpContact {
    const LONGEST: usize = 500;

    pub fn text(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for HelpContact {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        // Browsers send the lines of a form with `\r\n`.
        match text.trim().replace("\r\n", "\n") {
            text if text.is_empty() => Err(lang::get!("give a text")),
            text if text.chars().count() > Self::LONGEST => {
                Err(lang::get!("give at most :max characters", max = Self::LONGEST))
            }
            text => Ok(Self(text)),
        }
    }
}
