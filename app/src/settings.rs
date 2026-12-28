//! What an administrator can change while the system runs. Each setting is an application-wide feature flag of
//! Laravel: it is stored in the database, and every request and job reads it again.
//!
//! The function of a setting gives its default. Laravel stores the default when the setting is first read, so a new
//! default does not reach a system that is already in use. If a stored value no longer fits its type, Laravel goes
//! back to the default. So when a type changes, convert the stored values in a migration.

mod brand;
mod institute;
mod mail;
mod privacy;
mod secret;

use std::num::{NonZeroU32, NonZeroU64};

use laravel::feature::{self, AnyFlag, flag};
use laravel::lang;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use self::brand::{InstituteLogo, InstituteName};
pub use self::institute::{Google, Institute, Microsoft, OPENID, OpenId, System};
pub use self::mail::{Encryption, MailServer};
pub use self::privacy::PrivacyNotice;
pub use self::secret::Secret;
use crate::services::institute_brand;
use crate::services::language::Language;
use crate::services::large_files::{MAX_PARTS, PART_SIZE};

/// Also the limits while there is no value, because questions without a limit could keep the server busy for ever.
pub const QUESTION_SECONDS: NonZeroU32 = NonZeroU32::new(20).unwrap();
pub const QUESTIONS_PER_MINUTE: NonZeroU32 = NonZeroU32::new(30).unwrap();

/// What `settings:list` and the page of the administrators say about each setting.
pub fn describe(name: &str) -> Option<&'static str> {
    Some(match name {
        "institute_name" => {
            "The name of the institute that runs this system. It stands below the logo of Geotrove, in the menu, on the \
             start, sign-in and error pages, and in emails. Not set: only Geotrove shows"
        }
        "institute_logo" => {
            "The logo of the institute that runs this system, for the same places as institute_name. A PNG or JPEG \
             picture in RGB colours that is easy to see on white, of at most 2 MB and 4,000 pixels on each side, uploaded on the administrators' settings page. Not set: only the \
             logo of Geotrove shows"
        }
        "privacy_notice" => {
            "What your institute says about personal data: who is responsible, how to reach them, and how long you keep \
             what. Plain text of up to 20,000 characters. It stands on the privacy page above what Geotrove itself \
             stores. Not set: only the second part shows"
        }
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
        "mail_password" => "The password for the user name of the mail server",
        "mail_server" => {
            "Where email goes: host and from (the sender's address), and if needed port, encryption (starttls, tls or \
             none) and username. Not set: emails, with their secret links, are only written to the log"
        }
        "default_language" => {
            "The language of pages and emails for people who have not chosen one: en (English) or de (German)"
        }
        "open_registration" => {
            "Whether anyone may create an account. If not, only people with an invitation or an institute account can"
        }
        "require_two_step" => {
            "Whether everyone who logs in with a password must use two-step sign-in. People without it can then only \
             set it up, and their access tokens wait until they have. People who have only \
             an institute account and no password here are not asked"
        }
        "help_contact" => {
            "Whom to ask for help, as the help page and the form that reports a photo say it, such as a sentence with an email address, of up to 500 \
             characters. Not set: the page only links to the guide"
        }
        "upload_limit" => "The largest file people may upload. Stored in bytes",
        "storage_limit" => {
            "How much each person may store, map copies included. Stored in bytes. Administrators can give single \
             accounts another limit. Not set: no limit"
        }
        "disk_warning" => {
            "Warn administrators when less than this many percent of the disk are free (1 to 99). Off (false): never"
        }
        "backup_warning" => {
            "Warn administrators when no backup has finished for this many hours. Off (false): only when a backup fails"
        }
        "conversion_warning" => {
            "Warn administrators when a conversion has not ended after this many hours. Off (false): never"
        }
        "conversion_space" => {
            "How much disk conversions may take together; a file needs several times its own size. Stored in bytes. \
             Not set: the whole disk"
        }
        "leftovers_days" => {
            "Remove emails and other background work that failed, and invitations that were used or have run out, this \
             many days later. Failed work cannot be sent again after that"
        }
        "messages_per_day" => {
            "How many messages each person may send to owners of datasets in a row. The allowance fills up again over a \
             day"
        }
        "reports_per_day" => "How many photos each person may report in a row. The allowance fills up again over a day",
        "guest_reports_per_day" => {
            "How many photos one network address may report in a row without a confirmed account. The allowance fills up \
             again over a day"
        }
        "guest_tiles" => {
            "How many map tiles and photos of public datasets one network address may ask for in a minute without a \
             confirmed account. The photos of the public list count for everyone"
        }
        "guest_downloads" => {
            "How many downloads of public datasets, or pieces of them, one network address may start in a minute without \
             a confirmed account. The public list of photos counts for everyone"
        }
        "export_seconds" => "How long a download as CSV or GeoJSON may take, in seconds",
        "question_seconds" => "How long the answer to a question about the data of one dataset may take, in seconds",
        "questions_per_minute" => {
            "How many questions about the data of datasets each token or account may ask in a minute, also by looking \
             through a table or tapping a raster. Guests count by their network address"
        }
        _ => return None,
    })
}

/// How the page of the administrators calls a setting.
pub fn title(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// Whether a setting is a [`Secret`], which the commands ask for and never show.
pub fn is_secret(name: &str) -> bool {
    matches!(
        name,
        "mail_password" | "microsoft_client_secret" | "google_client_secret" | "openid_client_secret"
    )
}

/// Whether administrators may change it on their page. The others can only be changed on the server: whoever decides
/// where email goes gets the links that reset passwords, and could open private data with them. `require_two_step` is
/// about signing in too, but it opens nothing in either position.
pub fn is_open_to_administrators(name: &str) -> bool {
    can_be_off(name)
        || is_text(name)
        || is_picture(name)
        || matches!(
            name,
            "default_language"
                | "open_registration"
                | "require_two_step"
                | "upload_limit"
                | "storage_limit"
                | "conversion_space"
                | "leftovers_days"
        )
}

/// Whether it is any text, also one that looks like a number.
pub fn is_text(name: &str) -> bool {
    matches!(name, "institute_name" | "default_language") || has_many_lines(name)
}

/// Whether it is a text of many lines.
pub fn has_many_lines(name: &str) -> bool {
    matches!(name, "privacy_notice" | "help_contact")
}

/// Whether it is a picture, which only a form can send.
pub fn is_picture(name: &str) -> bool {
    name == "institute_logo"
}

/// Whether it is a limit of a warning, which has a number or is off. Off is written as `false`.
pub fn can_be_off(name: &str) -> bool {
    matches!(name, "disk_warning" | "backup_warning" | "conversion_warning")
}

/// The values that a setting can have, if it has only a few words to choose from.
pub fn choices(name: &str) -> Vec<&'static str> {
    match name {
        "default_language" => Language::ALL.map(Language::code).to_vec(),
        _ => Vec::new(),
    }
}

/// Whether its number is one of bytes.
pub fn is_in_bytes(name: &str) -> bool {
    matches!(name, "upload_limit" | "storage_limit" | "conversion_space")
}

/// The value as people may see it, or nothing if it is not set.
pub fn shown(setting: &AnyFlag, value: &Value) -> Option<String> {
    match value {
        // How Laravel stores the absence of a value.
        Value::Bool(false) if setting.is_rich() => None,
        _ if is_secret(setting.name()) => Some(lang::get!("set, not shown")),
        value if is_picture(setting.name()) => Some(lang::get!(
            ":width × :height pixels",
            width = value["width"],
            height = value["height"]
        )),
        Value::String(text) => Some(text.clone()),
        value => Some(value.to_string()),
    }
}

/// Checks and stores a value that someone typed. If it does not fit, the old one stays, and the error has the status 422
/// and a message for that person.
pub async fn store(setting: &AnyFlag, text: &str) -> laravel::Result<()> {
    if is_picture(setting.name()) {
        return Err(laravel::abort_with(
            422,
            lang::get!("A picture is uploaded on the settings page of the administrators"),
        ));
    }
    let value = if is_secret(setting.name()) {
        serde_json::to_value(Secret::new(text)?)?
    } else if is_text(setting.name()) {
        Value::from(text)
    } else {
        match serde_json::from_str(text) {
            Ok(value) => value,
            Err(error) if text.trim_start().starts_with('{') => {
                return Err(laravel::abort_with(
                    422,
                    lang::get!("The value is not written as JSON: :error", error = error),
                ));
            }
            // A word that is not JSON does not fit any setting. Laravel says so.
            Err(_) => Value::from(text),
        }
    };

    if value == Value::Bool(false) && (can_be_off(setting.name()) || !setting.is_rich()) {
        feature::deactivate(setting).await
    } else {
        feature::activate_with(setting, value).await
    }
}

/// Gives a setting its default again.
pub async fn reset(setting: &AnyFlag) -> laravel::Result<()> {
    if is_picture(setting.name()) {
        institute_brand::remove_logo().await
    } else {
        feature::forget(setting).await
    }
}

#[flag]
pub fn institute_name() -> Option<InstituteName> {
    None
}

#[flag]
pub fn institute_logo() -> Option<InstituteLogo> {
    None
}

#[flag]
pub fn privacy_notice() -> Option<PrivacyNotice> {
    None
}

#[flag]
pub fn default_language() -> Option<Language> {
    Some(Language::En)
}

#[flag]
pub fn open_registration() -> bool {
    false
}

#[flag]
pub fn require_two_step() -> bool {
    false
}

#[flag]
pub fn help_contact() -> Option<HelpContact> {
    None
}

/// The institute's own words on whom to ask. The page shows them as text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct HelpContact(String);

impl HelpContact {
    const LONGEST: usize = 500;

    pub fn text(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for HelpContact {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        // Browsers send the lines of a form with `\r\n`.
        match text.trim().replace("\r\n", "\n") {
            text if text.is_empty() => Err(lang::get!("give a text")),
            text if text.chars().count() > Self::LONGEST => {
                Err(lang::get!("give at most :max characters", max = Self::LONGEST))
            }
            text => Ok(Self(text)),
        }
    }
}

#[flag]
pub fn upload_limit() -> Option<UploadLimit> {
    Some(UploadLimit::default())
}

#[flag]
pub fn storage_limit() -> Option<NonZeroU64> {
    None
}

#[flag]
pub fn conversion_space() -> Option<NonZeroU64> {
    None
}

#[flag]
pub fn messages_per_day() -> Option<NonZeroU32> {
    NonZeroU32::new(10)
}

#[flag]
pub fn reports_per_day() -> Option<NonZeroU32> {
    NonZeroU32::new(20)
}

/// A person who moves a map asks for about 150 tiles a minute, so this lets some 40 of them share one address.
#[flag]
pub fn guest_reports_per_day() -> Option<NonZeroU32> {
    NonZeroU32::new(5)
}

#[flag]
pub fn guest_tiles() -> Option<NonZeroU32> {
    NonZeroU32::new(6000)
}

#[flag]
pub fn guest_downloads() -> Option<NonZeroU32> {
    NonZeroU32::new(60)
}

/// Such a download keeps a program running for as long as the browser takes it.
pub const EXPORT_SECONDS: NonZeroU32 = NonZeroU32::new(6 * 3600).unwrap();

#[flag]
pub fn export_seconds() -> Option<NonZeroU32> {
    Some(EXPORT_SECONDS)
}

#[flag]
pub fn question_seconds() -> Option<NonZeroU32> {
    Some(QUESTION_SECONDS)
}

#[flag]
pub fn questions_per_minute() -> Option<NonZeroU32> {
    Some(QUESTIONS_PER_MINUTE)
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

#[flag]
pub fn leftovers_days() -> Option<Days> {
    Some(Days::default())
}

/// How long to keep something, in days. Ten years at most, so that it can be taken from the current time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct Days(u16);

impl Days {
    const MOST: u16 = 3650;

    pub fn get(self) -> i64 {
        self.0.into()
    }
}

impl Default for Days {
    fn default() -> Self {
        Self(30)
    }
}

impl TryFrom<u64> for Days {
    type Error = String;

    fn try_from(days: u64) -> Result<Self, String> {
        match u16::try_from(days) {
            Ok(days @ 1..=Self::MOST) => Ok(Self(days)),
            _ => Err(lang::get!("give a number of days from 1 to :max", max = Self::MOST)),
        }
    }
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
            _ => Err(lang::get!("give a number of percent from 1 to 99")),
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
            _ => Err(lang::get!("give a number of hours from 1 to :max", max = Self::MOST)),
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
            _ => Err(lang::get!("give a number of bytes from 1 to :max", max = Self::HIGHEST)),
        }
    }
}
