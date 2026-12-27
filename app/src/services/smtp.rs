//! The `smtp` mail transport, which Laravel for Rust does not have.

use std::time::Duration;

use laravel::mail::{Address, Email, SentMessage, Transport};
use laravel::queue::Refused;
use lettre::address::Envelope;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::config::mail::{Encryption, Smtp};

/// How long the server may take over each step.
const TIMEOUT: Duration = Duration::from_secs(10);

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
            .timeout(Some(TIMEOUT));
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

        match self.0.send_raw(&envelope, &message).await {
            Ok(_) => Ok(SentMessage::default()),
            // A 5xx answer: the same email would be refused again.
            Err(error) if error.is_permanent() => Err(Refused::new(error.to_string()).into()),
            Err(error) => Err(error.into()),
        }
    }
}

fn envelope_address(address: &Address) -> laravel::Result<lettre::Address> {
    Ok(address.email().parse()?)
}
