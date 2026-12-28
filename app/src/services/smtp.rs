//! Sends email through the mail server in the settings. Laravel for Rust has no SMTP transport, and reads the settings of
//! its own ones only at the start.

use std::time::Duration;

use laravel::feature;
use laravel::mail::{Address, Email, SentMessage, Transport};
use laravel::queue::Refused;
use lettre::address::Envelope;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::services::warnings;
use crate::settings::{self, Encryption, MailServer};

/// How long one email may take. Lettre limits only the connecting, and a queued email's job is cut
/// off after a minute without a word about the server.
const TIMEOUT: Duration = Duration::from_secs(20);

/// Reads the settings for each email, so that a change needs no restart.
pub struct SmtpTransport;

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let Some(server) = feature::value(settings::mail_server).await? else {
            log(email);
            warnings::email_is_off().await.unwrap_or_else(laravel::report);
            return Ok(SentMessage::default());
        };
        let sent = async {
            let credentials = match &server.username {
                Some(username) => Some(Credentials::new(username.clone(), password().await?)),
                None => None,
            };
            deliver(email, &server, credentials).await
        }
        .await;
        // Email cannot report itself, so this goes to the administration screens. Trouble with that must not turn a
        // sent email into a failed one, or it would be sent again.
        warnings::email_sent(sent.is_ok()).await.unwrap_or_else(laravel::report);

        sent
    }
}

async fn password() -> laravel::Result<String> {
    let password = feature::value(settings::mail_password)
        .await?
        .ok_or_else(|| laravel::Error::msg("the mail server has a user name but no password; set `mail_password`"))?;

    password
        .reveal()
        .map_err(|error| error.context("`mail_password` cannot be read"))
}

/// Without a mail server, to try things out. The text holds the secret links.
fn log(email: &Email) {
    let to: Vec<_> = email.to().iter().map(ToString::to_string).collect();
    tracing::info!(
        to = to.join(", "),
        subject = email.subject(),
        text = email.text(),
        "Mail logged"
    );
}

pub async fn deliver(
    email: &Email,
    server: &MailServer,
    credentials: Option<Credentials>,
) -> laravel::Result<SentMessage> {
    let recipients = [email.to(), email.cc(), email.bcc()]
        .into_iter()
        .flatten()
        .map(envelope_address)
        .collect::<laravel::Result<_>>()?;
    let envelope = Envelope::new(Some(server.from.clone()), recipients)?;
    let message = with_sender(email.to_mime().await?, email, &server.from);

    // Both kinds of encryption check the server's certificate against the system's store.
    let tls = match server.encryption {
        Encryption::Starttls => Tls::Required(TlsParameters::new(server.host.clone())?),
        Encryption::Tls => Tls::Wrapper(TlsParameters::new(server.host.clone())?),
        Encryption::None => Tls::None,
    };
    let mut connection = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&server.host)
        .port(server.port())
        .tls(tls)
        // For the connecting, so that a next address of the host still gets its turn.
        .timeout(Some(TIMEOUT / 2));
    if let Some(credentials) = credentials {
        connection = connection.credentials(credentials);
    }

    let answer = tokio::time::timeout(TIMEOUT, connection.build().send_raw(&envelope, &message))
        .await
        .map_err(|_| {
            std::io::Error::other(format!(
                "the mail server did not finish within {} seconds; check the host, port and encryption in `mail_server`",
                TIMEOUT.as_secs()
            ))
        })?;

    match answer {
        Ok(_) => Ok(SentMessage::default()),
        // A 5xx answer is the server's final word. After a setting is fixed, `queue:retry` sends it again.
        Err(error) if error.is_permanent() => Err(Refused::new(error.to_string()).into()),
        Err(error) => Err(error.into()),
    }
}

/// Puts the real sender into the headers `From` and `Message-ID`. Laravel does not let a mailer change an email.
fn with_sender(message: Vec<u8>, email: &Email, sender: &lettre::Address) -> Vec<u8> {
    let end = message
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .unwrap_or(message.len());
    let (headers, body) = message.split_at(end);
    let old = email.from().email();
    let id = |address: &str| format!("<{}@{}>", email.id(), address.rsplit('@').next().unwrap_or_default());
    let headers = String::from_utf8_lossy(headers)
        .replace(&format!("<{old}>"), &format!("<{sender}>"))
        .replace(&id(old), &id(sender.as_ref()));

    [headers.as_bytes(), body].concat()
}

fn envelope_address(address: &Address) -> laravel::Result<lettre::Address> {
    Ok(address.email().parse()?)
}
