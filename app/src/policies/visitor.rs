use laravel::auth::{Auth, Authorizable, MustVerifyEmail};

use crate::models::User;

/// Whoever is asking: the account, if there is one, and the way they came in.
///
/// Every access rule takes a visitor and not a user, so that no rule can forget the way in.
#[derive(Clone, Debug)]
pub struct Visitor {
    user: Option<User>,
    through: Through,
}

/// The way in. Access tokens will add theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Through {
    Browser,
}

impl Authorizable for Visitor {}

impl Visitor {
    pub async fn of(auth: &Auth<User>) -> laravel::Result<Self> {
        Ok(Self::in_browser(auth.user().await?))
    }

    /// A person with all that their account allows. Only for someone other than whoever sent the
    /// request, or who signed in during it. For the sender, use `of`, which knows the way in.
    pub fn in_browser(user: Option<User>) -> Self {
        Self {
            user,
            through: Through::Browser,
        }
    }

    /// The account, if it may own and receive data. Anyone else counts as a guest.
    pub fn account(&self) -> Option<&User> {
        self.user
            .as_ref()
            .filter(|user| user.has_verified_email() && user.disabled_at.is_none())
    }

    pub fn through(&self) -> Through {
        self.through
    }

    /// The same visitor as the database knows them now. For checks during a long answer.
    pub async fn reload(&self) -> laravel::Result<Self> {
        let user = match &self.user {
            Some(user) => user.fresh().await?,
            None => None,
        };

        Ok(Self {
            user,
            through: self.through,
        })
    }
}
