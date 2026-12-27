//! Access tokens: who uses one, and what it may do. Laravel stores them, with only a hash of the secret.

use laravel::auth::{NewAccessToken, PersonalAccessToken, Scopes};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// Read what the account may read.
pub const READ: &str = "read";
/// Create datasets, edit them and upload files.
pub const WRITE: &str = "write";
/// Decide who else gets access. No token for an assistant has it.
pub const SHARE: &str = "share";
/// Marks the token of a script.
const SCRIPT: &str = "script";

/// Who a token is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Holder {
    Script,
    Assistant,
}

impl Holder {
    /// Reads the scopes themselves and not `token_can`, which says yes to everything for a browser.
    /// A token without a clear mark counts as an assistant's, which may do less.
    pub fn of(token: &PersonalAccessToken) -> Self {
        match &token.scopes {
            Scopes::Only(scopes) if scopes.contains(SCRIPT) => Self::Script,
            _ => Self::Assistant,
        }
    }

    fn scopes(self, may_write: bool) -> Vec<&'static str> {
        match (self, may_write) {
            (Self::Script, false) => vec![SCRIPT, READ],
            (Self::Script, true) => vec![SCRIPT, READ, WRITE, SHARE],
            (Self::Assistant, false) => vec![READ],
            (Self::Assistant, true) => vec![READ, WRITE],
        }
    }
}

/// Whether the end date has passed. Laravel refuses such a token itself, but still lists it.
pub fn has_expired(token: &PersonalAccessToken) -> bool {
    token.expires_at.is_some_and(|end| end <= laravel::now().into())
}

pub async fn issue(
    user: &User,
    name: &str,
    holder: Holder,
    may_write: bool,
    days: i64,
) -> laravel::Result<NewAccessToken> {
    PersonalAccessToken::create(user, name)
        .scopes(holder.scopes(may_write))
        .expires_in(days.days())
        .await
}
