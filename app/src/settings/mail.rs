use std::num::NonZeroU16;

use lettre::Address;
use serde::{Deserialize, Serialize};

/// The mail server that sends all email.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "Unchecked")]
pub struct MailServer {
    pub host: String,
    /// The sender. Most mail servers accept only addresses of their own domain.
    pub from: Address,
    #[serde(skip_serializing_if = "Option::is_none")]
    port: Option<NonZeroU16>,
    pub encryption: Encryption,
    /// Without it, there is no sign-in. The password is a setting of its own, because it is secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Encryption {
    /// The connection starts in clear text and must switch to TLS before anything else is said.
    #[default]
    Starttls,
    /// TLS from the first byte.
    Tls,
    /// For a mail server on the same machine or on a network nobody else is on.
    None,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unchecked {
    host: String,
    from: Address,
    port: Option<NonZeroU16>,
    #[serde(default)]
    encryption: Encryption,
    username: Option<String>,
}

impl TryFrom<Unchecked> for MailServer {
    type Error = &'static str;

    fn try_from(server: Unchecked) -> Result<Self, Self::Error> {
        let Unchecked {
            host,
            from,
            port,
            encryption,
            username,
        } = server;
        if host.is_empty() || host.contains(char::is_whitespace) {
            return Err("give the name of the mail server as `host`, without spaces");
        }
        // Other addresses need an extension that not every mail server has.
        if !AsRef::<str>::as_ref(&from).is_ascii() {
            return Err("give a `from` address without special letters");
        }
        if username.as_deref() == Some("") {
            return Err("leave out `username` when the server asks for none");
        }
        if encryption == Encryption::None && username.is_some() {
            return Err("leave out `username` when `encryption` is `none`, or the password would travel unencrypted");
        }

        Ok(Self {
            host,
            from,
            port,
            encryption,
            username,
        })
    }
}

impl MailServer {
    pub fn port(&self) -> u16 {
        match (self.port, self.encryption) {
            (Some(port), _) => port.get(),
            (None, Encryption::Starttls) => 587,
            (None, Encryption::Tls) => 465,
            (None, Encryption::None) => 25,
        }
    }
}
