use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;

use laravel::config::mail::{Mail, MailerConfig};
use laravel::config::{self, Env};

#[config::section]
fn mail(env: &Env) -> Mail {
    let mut mail = Mail::from_env(env);

    // Read only when chosen, so that the other mailers need none of these.
    if mail.default == "smtp" {
        mail.add_mailer("smtp", MailerConfig::custom("smtp").settings(Smtp::from_env(env)));
    }

    mail
}

/// The mail server of the `smtp` mailer.
#[derive(Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub encryption: Encryption,
    /// The user name and password, when the server asks for them.
    pub credentials: Option<(String, String)>,
}

impl Smtp {
    /// Records every setting that cannot work, so that the application refuses to start.
    fn from_env(env: &Env) -> Self {
        let encryption = env.get("MAIL_ENCRYPTION").unwrap_or(Encryption::Starttls);
        let port = env.get("MAIL_PORT").map(NonZeroU16::get);
        let username = env.get::<String>("MAIL_USERNAME");
        let password = env.get::<String>("MAIL_PASSWORD");

        if encryption == Encryption::None {
            // Its only use is to report the setting.
            env.get::<NotWithoutEncryption>("MAIL_USERNAME");
        }
        // Each needs the other.
        let credentials = (username.is_some() || password.is_some()).then(|| {
            (
                env.require::<String>("MAIL_USERNAME"),
                env.require::<String>("MAIL_PASSWORD"),
            )
        });

        Self {
            host: env.require("MAIL_HOST"),
            port: port.unwrap_or(encryption.usual_port()),
            encryption,
            credentials,
        }
    }
}

impl fmt::Debug for Smtp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Smtp")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("encryption", &self.encryption)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encryption {
    /// The connection starts in clear text and must switch to TLS before anything else is said.
    Starttls,
    /// TLS from the first byte.
    Tls,
    /// For a mail server on the same machine or on a network nobody else is on.
    None,
}

impl Encryption {
    fn usual_port(self) -> u16 {
        match self {
            Self::Starttls => 587,
            Self::Tls => 465,
            Self::None => 25,
        }
    }
}

impl FromStr for Encryption {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "starttls" => Ok(Self::Starttls),
            "tls" => Ok(Self::Tls),
            "none" => Ok(Self::None),
            _ => Err("give `starttls`, `tls` or `none`".into()),
        }
    }
}

struct NotWithoutEncryption;

impl FromStr for NotWithoutEncryption {
    type Err = &'static str;

    fn from_str(_: &str) -> Result<Self, Self::Err> {
        Err("leave it empty with `MAIL_ENCRYPTION=none`, or the password would travel unencrypted")
    }
}
