use laravel::config::mail::{Mail, MailerConfig};
use laravel::config::{self, Env};
use laravel::mail::Address;

/// The mailer for all email. It reads the settings `mail_server` and `mail_password` for each one.
pub const MAILER: &str = "smtp";

/// Stands for the sender in every email until [`MAILER`] puts in the one from the settings. An email that waits in
/// the queue thus gets the sender that is right when it is sent. `.invalid` belongs to nobody.
const SENDER: &str = "sender@geotrove.invalid";

#[config::section]
fn mail(env: &Env) -> Mail {
    let mut mail = Mail::from_env(env);
    mail.default = MAILER.to_owned();
    mail.from = match mail.from.name() {
        Some(name) => Address::new(SENDER).with_name(name),
        None => Address::new(SENDER),
    };
    mail.add_mailer(MAILER, MailerConfig::custom(MAILER));
    // An email in the queue names its mailer, and older ones may wait for this one.
    mail.add_mailer("resend", MailerConfig::custom(MAILER));

    mail
}
