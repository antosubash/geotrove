use laravel::lang;
use serde::{Deserialize, Serialize};

/// What the institute itself writes about personal data. The page shows it as text, so nothing in it is ever run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct PrivacyNotice(String);

impl PrivacyNotice {
    pub const LONGEST: usize = 20_000;
}

impl TryFrom<String> for PrivacyNotice {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        // Browsers send the lines of a form with `\r\n`.
        let text = text.trim().replace("\r\n", "\n");
        let is_odd = |letter: char| letter.is_control() && !matches!(letter, '\n' | '\t');
        if text.is_empty() || text.chars().count() > Self::LONGEST || text.contains(is_odd) {
            return Err(lang::get!(
                "give a plain text of 1 to :max characters",
                max = Self::LONGEST
            ));
        }

        Ok(Self(text))
    }
}
