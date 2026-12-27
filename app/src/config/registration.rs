use std::str::FromStr;

use laravel::config::{Env, Section};

/// Who may create an account.
#[derive(Clone, Copy, PartialEq, Eq, Section)]
pub struct Registration {
    /// Anyone, or else only people with an invitation or an institute account.
    #[env(with = open_from_env, default = true)]
    pub open: bool,
}

fn open_from_env(env: &Env) -> Option<bool> {
    env.get("REGISTRATION").map(|Open(open)| open)
}

struct Open(bool);

impl FromStr for Open {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "open" => Ok(Self(true)),
            "invited" => Ok(Self(false)),
            _ => Err("write `open` or `invited`".to_owned()),
        }
    }
}
