//! The `smtp` mail transport, which Laravel for Rust does not have.

use std::time::Duration;

use laravel::mail::{Address, Email, SentMessage, Transport};
use laravel::queue::Refused;
use lettre::address::Envelope;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::config::mail::{Encryption, Smtp};

/// How long one email may take. Lettre limits only the connecting, and a queued email's job is cut
/// off after a minute without a word about the server.
const TIMEOUT: Duration = Duration::from_secs(20);

pub struct SmtpTransport(AsyncSmtpTransport<Tokio1Executor>);

impl SmtpTransport {
    pub fn new(settings: &Smtp) -> laravel::Result<Self> {
        // Both kinds of encryption check the server's certificate against the system's store.
        let tls = match settings.encryption {
            Encryption::Starttls => Tls::Required(TlsParameters::new(settings.host.clone())?),
            Encryption::Tls => Tls::Wrapper(TlsParameters::new(settings.host.clone())?),
            Encryption::None => Tls::None,
        };
        let mut server = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&settings.host)
            .port(settings.port)
            .tls(tls)
            // For the connecting, so that a next address of the host still gets its turn.
            .timeout(Some(TIMEOUT / 2));
        if let Some((username, password)) = &settings.credentials {
            server = server.credentials(Credentials::new(username.clone(), password.clone()));
        }

        Ok(Self(server.build()))
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let recipients = [email.to(), email.cc(), email.bcc()]
            .into_iter()
            .flatten()
            .map(envelope_address)
            .collect::<laravel::Result<_>>()?;
        let envelope = Envelope::new(Some(envelope_address(email.from())?), recipients)?;
        let message = email.to_mime().await?;

        let answer = tokio::time::timeout(TIMEOUT, self.0.send_raw(&envelope, &message))
            .await
            .map_err(|_| {
                std::io::Error::other(format!(
                    "the mail server did not finish within {} seconds; check MAIL_HOST, MAIL_PORT and MAIL_ENCRYPTION",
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
}

fn envelope_address(address: &Address) -> laravel::Result<lettre::Address> {
    Ok(address.email().parse()?)
}
