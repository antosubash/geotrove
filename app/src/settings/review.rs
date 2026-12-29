use laravel::lang;
use serde::{Deserialize, Serialize};

/// The name of the group whose members look at a dataset before everyone gets it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Reviewers(String);

impl Reviewers {
    /// As long as the name of a group can be.
    const LONGEST: usize = 255;

    pub fn group(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Reviewers {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        // As the names of groups are stored.
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > Self::LONGEST || name.chars().any(char::is_control) {
            return Err(lang::get!("give the name of a group"));
        }

        Ok(Self(name))
    }
}
