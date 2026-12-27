use laravel::mail::Mailable;
use serde::Serialize;

use crate::models::User;

/// Who invites. The email and the page name them with their address, so that people can check it.
#[derive(Clone, Debug, Serialize)]
pub struct Inviter {
    pub name: String,
    pub email: String,
}

impl From<&User> for Inviter {
    fn from(user: &User) -> Self {
        Self {
            name: user.name.clone(),
            email: user.email.clone(),
        }
    }
}

/// Tells the owner of datasets that their project is gone, and that nobody sees them through it any more.
#[derive(Mailable)]
#[mail(subject = "Your datasets are held back")]
pub struct HeldBackEmail {
    pub app: String,
    pub titles: Vec<String>,
    pub url: String,
}

/// Says nothing about the dataset, because an address can be mistyped.
#[derive(Mailable)]
#[mail(subject = "You are invited to {app}")]
pub struct InvitationEmail {
    pub app: String,
    /// Nobody, if the invitation was made on the server.
    pub inviter: Option<Inviter>,
    /// Holds the secret, so it goes nowhere but into this email.
    pub url: String,
    pub days: i64,
}
