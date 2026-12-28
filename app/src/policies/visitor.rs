use laravel::auth::{Auth, Authorizable, MustVerifyEmail, PersonalAccessToken};

use crate::models::{User, Way};
use crate::services::tokens::{self, Holder};

/// Whoever is asking: the account, if there is one, and the way they came in.
///
/// Every access rule takes a visitor and not a user, so that no rule can forget the way in.
#[derive(Clone, Debug)]
pub struct Visitor {
    user: Option<User>,
    through: Through,
}

/// The way in. A token comes with its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Through {
    Browser,
    Script(i64),
    Assistant(i64),
}

impl Through {
    /// As the access log writes it.
    pub fn way(self) -> Way {
        match self {
            Self::Browser => Way::Browser,
            Self::Script(_) => Way::Script,
            Self::Assistant(_) => Way::Assistant,
        }
    }
}

impl Authorizable for Visitor {}

impl Visitor {
    pub async fn of(auth: &Auth<User>) -> laravel::Result<Self> {
        let user = auth.user().await?;

        Ok(match (user, auth.token().await?) {
            (Some(user), Some(token)) => Self::with_token(user, &token),
            (user, _) => Self::in_browser(user),
        })
    }

    /// A person with all that their account allows. Only for someone other than whoever sent the
    /// request, or who signed in during it. For the sender, use `of`, which knows the way in.
    pub fn in_browser(user: Option<User>) -> Self {
        Self {
            user,
            through: Through::Browser,
        }
    }

    /// The owner of a token, with what the token leaves of their rights.
    pub fn with_token(user: User, token: &PersonalAccessToken) -> Self {
        Self {
            user: Some(user),
            through: match Holder::of(token) {
                Holder::Script => Through::Script(token.id),
                Holder::Assistant => Through::Assistant(token.id),
            },
        }
    }

    /// The same person, with what is left for an assistant. For `/mcp`, where every token counts as one.
    pub fn as_assistant(self) -> Self {
        Self {
            through: match self.through {
                Through::Script(id) | Through::Assistant(id) => Through::Assistant(id),
                Through::Browser => Through::Browser,
            },
            ..self
        }
    }

    /// The account, if it may own and receive data. Anyone else counts as a guest.
    pub fn account(&self) -> Option<&User> {
        self.user
            .as_ref()
            .filter(|user| user.has_verified_email() && user.disabled_at.is_none())
    }

    /// Whether the institute counts them among its staff at this moment.
    pub fn is_staff(&self) -> bool {
        self.account()
            .and_then(User::staff_date)
            .is_some_and(|until| until > laravel::now().into())
    }

    pub fn through(&self) -> Through {
        self.through
    }

    pub fn token_id(&self) -> Option<i64> {
        match self.through {
            Through::Browser => None,
            Through::Script(id) | Through::Assistant(id) => Some(id),
        }
    }

    /// The same visitor as the database knows them now. For checks during a long answer. Fails if
    /// their token has ended.
    pub async fn reload(&self) -> laravel::Result<Self> {
        let user = match &self.user {
            Some(user) => user.fresh().await?,
            None => None,
        };
        let Some(id) = self.token_id() else {
            return Ok(Self::in_browser(user));
        };

        let ended = || laravel::abort(401);
        let user = user.ok_or_else(ended)?;
        PersonalAccessToken::find(&user, id)
            .await?
            .filter(|token| !tokens::has_expired(token))
            .ok_or_else(ended)?;

        // The way in stays: a script's token still counts as an assistant's if it came to `/mcp`.
        Ok(Self {
            user: Some(user),
            through: self.through,
        })
    }
}
