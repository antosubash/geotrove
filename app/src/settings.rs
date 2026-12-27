//! What an administrator can change while the system runs. Each setting is an application-wide feature flag of
//! Laravel: it is stored in the database, and every request and job reads it again.
//!
//! The function of a setting gives its default. Laravel stores the default when the setting is first read, so a new
//! default does not reach a system that is already in use. If a stored value no longer fits its type, Laravel goes
//! back to the default. So when a type changes, convert the stored values in a migration.

mod institute;
mod mail;
mod secret;

use std::num::NonZeroU64;

use laravel::feature::{self, AnyFlag, flag};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use self::institute::{Google, Institute, Microsoft, OPENID, OpenId, System};
pub use self::mail::{Encryption, MailServer};
pub use self::secret::Secret;
use crate::services::large_files::{MAX_PARTS, PART_SIZE};

/// What `settings:list` says about each setting.
pub fn describe(name: &str) -> Option<&'static str> {
    Some(match name {
        "microsoft_client_secret" => "The secret of the client in microsoft_sign_in",
        "microsoft_sign_in" => {
            "Sign-in with Microsoft Entra ID: tenant, client_id, and if wanted name and staff_claim. \
             Works once microsoft_client_secret is set too. The README has examples. Not set: no such button"
        }
        "google_client_secret" => "The secret of the client in google_sign_in",
        "google_sign_in" => {
            "Sign-in with Google Workspace: domain, client_id, and if wanted name and staff_claim. \
             Works once google_client_secret is set too. The README has examples. Not set: no such button"
        }
        "openid_client_secret" => "The secret of the client in openid_sign_in",
        "openid_sign_in" => {
            "Sign-in with any other OpenID Connect system: authorize_url, token_url, user_url, client_id, and if \
             wanted name and staff_claim. Works once openid_client_secret is set too. The README has examples. \
             Not set: no such button"
        }
        "mail_password" => "The password of the user name in mail_server",
        "mail_server" => {
            "Where email goes: host and from (the sender's address), and if needed port, encryption (starttls, tls or \
             none) and username. Not set: emails, with their secret links, are only written to the log"
        }
        "open_registration" => {
            "Whether anyone may create an account (true), or only people with an invitation or an institute account (false)"
        }
        "upload_limit" => "The largest file people may upload, in bytes",
        "disk_warning" => {
            "Warn administrators when less than this many percent of the disk are free (1 to 99). false: never"
        }
        "backup_warning" => {
            "Warn administrators when no backup has finished for this many hours. false: only when a backup fails"
        }
        "conversion_warning" => {
            "Warn administrators when a conversion has not ended after this many hours. false: never"
        }
        "conversion_space" => {
            "How many bytes conversions may take on the disk together; a file needs several times its own size. \
             Not set: the whole disk"
        }
        _ => return None,
    })
}

/// Whether a setting is a [`Secret`], which the commands ask for and never show.
pub fn is_secret(name: &str) -> bool {
    matches!(
        name,
        "mail_password" | "microsoft_client_secret" | "google_client_secret" | "openid_client_secret"
    )
}

/// Checks and stores a value that someone typed. If it does not fit, the old one stays, and the error has the status 422
/// and a message for that person.
pub async fn store(setting: &AnyFlag, text: &str) -> laravel::Result<()> {
    let value = if is_secret(setting.name()) {
        serde_json::to_value(Secret::new(text)?)?
    } else {
        match serde_json::from_str(text) {
            Ok(value) => value,
            Err(error) if text.trim_start().starts_with('{') => {
                return Err(laravel::abort_with(
                    422,
                    format!("The value is not written as JSON: {error}"),
                ));
            }
            // A word that is not JSON does not fit any setting. Laravel says so.
            Err(_) => Value::from(text),
        }
    };

    // A warning has a limit or is off, and off is written as `false`.
    let can_be_off = matches!(setting.name(), "disk_warning" | "backup_warning" | "conversion_warning");
    if value == Value::Bool(false) && (can_be_off || !setting.is_rich()) {
        feature::deactivate(setting).await
    } else {
        feature::activate_with(setting, value).await
    }
}

#[flag]
pub fn open_registration() -> bool {
    true
}

#[flag]
pub fn upload_limit() -> Option<UploadLimit> {
    Some(UploadLimit::default())
}

#[flag]
pub fn conversion_space() -> Option<NonZeroU64> {
    None
}

#[flag]
pub fn microsoft_sign_in() -> Option<Microsoft> {
    None
}

#[flag]
pub fn microsoft_client_secret() -> Option<Secret> {
    None
}

#[flag]
pub fn google_sign_in() -> Option<Google> {
    None
}

#[flag]
pub fn google_client_secret() -> Option<Secret> {
    None
}

#[flag]
pub fn openid_sign_in() -> Option<OpenId> {
    None
}

#[flag]
pub fn openid_client_secret() -> Option<Secret> {
    None
}

#[flag]
pub fn mail_server() -> Option<MailServer> {
    None
}

#[flag]
pub fn mail_password() -> Option<Secret> {
    None
}

#[flag]
pub fn disk_warning() -> Option<FreePercent> {
    Some(FreePercent(10))
}

#[flag]
pub fn backup_warning() -> Option<Hours> {
    Some(Hours(48))
}

#[flag]
pub fn conversion_warning() -> Option<Hours> {
    Some(Hours(24))
}

/// A share of the disk that is free, in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct FreePercent(u8);

impl FreePercent {
    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u64> for FreePercent {
    type Error = String;

    fn try_from(percent: u64) -> Result<Self, String> {
        match u8::try_from(percent) {
            Ok(percent @ 1..=99) => Ok(Self(percent)),
            _ => Err("give a number of percent from 1 to 99".to_owned()),
        }
    }
}

/// A time to wait, in hours. Ten years at most, so that it can be taken from the current time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct Hours(u32);

impl Hours {
    const MOST: u32 = 87_600;

    pub fn get(self) -> i64 {
        self.0.into()
    }
}

impl TryFrom<u64> for Hours {
    type Error = String;

    fn try_from(hours: u64) -> Result<Self, String> {
        match u32::try_from(hours) {
            Ok(hours @ 1..=Self::MOST) => Ok(Self(hours)),
            _ => Err(format!("give a number of hours from 1 to {}", Self::MOST)),
        }
    }
}

/// The largest file, in bytes, that people may upload. No other place holds this number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct UploadLimit(u64);

impl UploadLimit {
    /// The largest limit that can work: S3 takes no more parts than this.
    const HIGHEST: u64 = MAX_PARTS * PART_SIZE;

    pub async fn current() -> laravel::Result<Self> {
        Ok(feature::value(upload_limit).await?.unwrap_or_default())
    }

    pub fn bytes(self) -> u64 {
        self.0
    }
}

impl Default for UploadLimit {
    fn default() -> Self {
        Self(1_000_000_000)
    }
}

impl TryFrom<u64> for UploadLimit {
    type Error = String;

    fn try_from(bytes: u64) -> Result<Self, String> {
        match bytes {
            1..=Self::HIGHEST => Ok(Self(bytes)),
            _ => Err(format!("give a number of bytes from 1 to {}", Self::HIGHEST)),
        }
    }
}
