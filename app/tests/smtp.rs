use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::config::mail::{Encryption, Smtp};
use app::models::User;
use app::services::smtp::SmtpTransport;
use laravel::foundation::StartupError;
use laravel::mail::{self, Message, Transport};
use laravel::model::create;
use laravel::queue::Refused;
use laravel::testing::prelude::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// What a mail server was told about one email.
#[derive(Clone, Debug, Default)]
struct Received {
    from: String,
    recipients: Vec<String>,
    data: String,
}

impl Received {
    /// The message with its quoted-printable line breaks and `=` signs undone, so links can be read.
    fn text(&self) -> String {
        self.data.replace("=\r\n", "").replace("=3D", "=")
    }
}

#[derive(Clone, Default)]
struct Server {
    port: u16,
    received: Arc<Mutex<Vec<Received>>>,
    sign_ins: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// A mail server without encryption, which answers `answer` to every recipient.
    async fn start(answer: &'static str) -> laravel::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let server = Self {
            port: listener.local_addr()?.port(),
            ..Self::default()
        };
        let shared = server.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                tokio::spawn(serve(socket, answer, shared.clone()));
            }
        });

        Ok(server)
    }

    fn received(&self) -> Vec<Received> {
        self.received.lock().map(|all| all.clone()).unwrap_or_default()
    }

    fn sign_ins(&self) -> Vec<String> {
        self.sign_ins.lock().map(|all| all.clone()).unwrap_or_default()
    }
}

async fn serve(socket: TcpStream, answer: &str, server: Server) -> std::io::Result<()> {
    let (read, mut write) = socket.into_split();
    let mut lines = BufReader::new(read).lines();
    let mut email = Received::default();
    write.write_all(b"220 test\r\n").await?;

    while let Some(line) = lines.next_line().await? {
        let command = line.to_ascii_uppercase();
        let reply = if command.starts_with("EHLO") {
            "250-test\r\n250-AUTH PLAIN\r\n250 8BITMIME".to_owned()
        } else if command.starts_with("AUTH") {
            if let Ok(mut all) = server.sign_ins.lock() {
                all.push(line.clone());
            }
            "235 OK".to_owned()
        } else if command.starts_with("MAIL FROM:") {
            email.from = address(&line);
            "250 OK".to_owned()
        } else if command.starts_with("RCPT TO:") {
            email.recipients.push(address(&line));
            answer.to_owned()
        } else if command == "DATA" {
            write.write_all(b"354 go on\r\n").await?;
            while let Some(line) = lines.next_line().await? {
                if line == "." {
                    break;
                }
                email.data.push_str(line.strip_prefix('.').unwrap_or(&line));
                email.data.push_str("\r\n");
            }
            if let Ok(mut all) = server.received.lock() {
                all.push(std::mem::take(&mut email));
            }
            "250 OK".to_owned()
        } else if command == "QUIT" {
            write.write_all(b"221 bye\r\n").await?;
            break;
        } else {
            "250 OK".to_owned()
        };
        write.write_all(format!("{reply}\r\n").as_bytes()).await?;
    }

    Ok(())
}

fn address(line: &str) -> String {
    let start = line.find('<').map_or(0, |at| at + 1);
    let end = line.find('>').unwrap_or(line.len());

    line.get(start..end).unwrap_or_default().to_owned()
}

/// An application that sends its email to the server at `port`.
fn sending_to(port: u16, encryption: &str) -> Application {
    smtp([
        ("MAIL_HOST", "127.0.0.1"),
        ("MAIL_PORT", &port.to_string()),
        ("MAIL_ENCRYPTION", encryption),
        ("MAIL_FROM_ADDRESS", "geotrove@institute.example"),
    ])
    .create()
}

fn smtp<'a>(settings: impl IntoIterator<Item = (&'a str, &'a str)>) -> laravel::foundation::ApplicationBuilder {
    app::testing::configure()
        .with_env("MAIL_MAILER", "smtp")
        .with_envs(settings)
}

#[laravel::test]
async fn the_account_emails_arrive_through_the_mail_server() -> laravel::Result<()> {
    let server = Server::start("250 OK").await?;
    let app = sending_to(server.port, "none");

    app.scope(async || {
        app.post("/register")
            .form([
                ("name", "Ada Lovelace"),
                ("email", "ada@example.org"),
                ("password", "correct-horse-battery"),
                ("password_confirmation", "correct-horse-battery"),
            ])
            .await
            .assert_authenticated();
        let other = create!(User::factory() { email: "grace@example.org" }).await?;
        app.post("/forgot-password")
            .form([("email", other.email.as_str())])
            .await
            .assert_redirect();

        let received = server.received();
        assert_eq!(received.len(), 2, "{received:?}");
        for (email, to, link) in [
            (&received[0], "ada@example.org", "/verify-email/"),
            (&received[1], "grace@example.org", "/reset-password?"),
        ] {
            assert_eq!(email.from, "geotrove@institute.example");
            assert_eq!(email.recipients, [to]);
            assert!(email.text().contains(link), "{}", email.data);
        }

        Ok(())
    })
    .await
}

#[laravel::test]
async fn hidden_recipients_get_the_email_without_being_named_in_it() -> laravel::Result<()> {
    let server = Server::start("250 OK").await?;
    let app = sending_to(server.port, "none");

    app.scope(async || {
        mail::to("ada@example.org")
            .bcc("audit@example.org")
            .send(Message::new().subject("Hello").text(".\nA line that is only a dot."))
            .await?;

        let received = server.received();
        assert_eq!(received[0].recipients, ["ada@example.org", "audit@example.org"]);
        assert!(!received[0].data.contains("audit@example.org"), "{}", received[0].data);
        assert!(received[0].data.contains("A line that is only a dot."));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn only_a_lasting_refusal_is_not_tried_again() -> laravel::Result<()> {
    for (answer, refused) in [("550 no such mailbox", true), ("451 try later", false)] {
        let server = Server::start(answer).await?;
        let app = sending_to(server.port, "none");

        app.scope(async || {
            let error = mail::to("ada@example.org")
                .send(Message::new().subject("Hello").text("Hi"))
                .await
                .unwrap_err();
            assert_eq!(
                error.downcast_ref::<Refused>().is_some(),
                refused,
                "{answer}: {error:?}"
            );
            assert_eq!(server.received().len(), 0, "{answer}");

            laravel::Result::<()>::Ok(())
        })
        .await?;
    }

    Ok(())
}

#[laravel::test]
async fn no_email_leaves_unencrypted_when_the_server_offers_no_encryption() -> laravel::Result<()> {
    for encryption in ["starttls", "tls"] {
        let server = Server::start("250 OK").await?;
        let app = sending_to(server.port, encryption);

        app.scope(async || {
            let _error = mail::to("ada@example.org")
                .send(Message::new().subject("Hello").text("Hi"))
                .await
                .unwrap_err();
            assert_eq!(server.received().len(), 0, "{encryption}");

            laravel::Result::<()>::Ok(())
        })
        .await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_server_that_says_nothing_does_not_hold_the_worker() -> laravel::Result<()> {
    // It takes the connection and never speaks, as a server does on port 465 when it is asked for STARTTLS.
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });

    let app = sending_to(port, "starttls");
    app.scope(async || {
        let send = mail::to("ada@example.org").send(Message::new().subject("Hello").text("Hi"));
        // A queued email's job is cut off after a minute.
        let sent = tokio::time::timeout(Duration::from_secs(45), send).await;
        assert!(sent.is_ok_and(|result| result.is_err()));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn the_user_name_and_password_are_given_to_the_server(app: Application) -> laravel::Result<()> {
    let server = Server::start("250 OK").await?;
    // Built by hand, because the settings allow no password without encryption.
    let transport = SmtpTransport::new(&Smtp {
        host: "127.0.0.1".into(),
        port: server.port,
        encryption: Encryption::None,
        credentials: Some(("geotrove".into(), "not-a-real-password".into())),
    })?;

    app.scope(async || {
        let email = mail::render(Message::new().to("ada@example.org").subject("Hello").text("Hi"))?;
        transport.send(&email).await?;
        // "\0geotrove\0not-a-real-password" in base64.
        assert_eq!(
            server.sign_ins(),
            ["AUTH PLAIN AGdlb3Ryb3ZlAG5vdC1hLXJlYWwtcGFzc3dvcmQ="]
        );

        Ok(())
    })
    .await
}

#[laravel::test]
async fn settings_that_cannot_work_stop_the_application() {
    let host = ("MAIL_HOST", "mail.institute.example");
    let user = ("MAIL_USERNAME", "geotrove");
    let password = ("MAIL_PASSWORD", "not-a-real-password");

    for (settings, named) in [
        (vec![], "MAIL_HOST"),
        (vec![host, ("MAIL_PORT", "0")], "MAIL_PORT"),
        (vec![host, ("MAIL_ENCRYPTION", "ssl")], "MAIL_ENCRYPTION"),
        (vec![host, user], "MAIL_PASSWORD"),
        (vec![host, password], "MAIL_USERNAME"),
        (vec![host, user, password, ("MAIL_ENCRYPTION", "none")], "MAIL_USERNAME"),
    ] {
        let Err(StartupError::Env(error)) = smtp(settings.clone()).try_create() else {
            panic!("{settings:?} should not start");
        };
        let error = error.to_string();
        assert!(error.contains(named), "{settings:?}: {error}");
        assert!(!error.contains(password.1), "{error}");
    }

    assert!(smtp([host, user, password]).try_create().is_ok());
}
