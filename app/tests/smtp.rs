use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::models::User;
use app::services::smtp::deliver;
use app::settings::{self, MailServer, Secret};
use laravel::mail::{self, Message};
use laravel::model::create;
use laravel::queue::Refused;
use laravel::testing::prelude::*;
use laravel::{db, feature};
use lettre::transport::smtp::authentication::Credentials;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

const SENDER: &str = "geotrove@institute.example";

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

/// Sends all email to the server at `port`.
async fn send_to(port: u16, encryption: &str) -> laravel::Result<()> {
    set(json!({
        "host": "127.0.0.1",
        "port": port,
        "encryption": encryption,
        "from": SENDER,
    }))
    .await
}

async fn set(server: Value) -> laravel::Result<()> {
    feature::activate_with(settings::mail_server, serde_json::from_value::<MailServer>(server)?).await
}

#[laravel::test]
async fn the_account_emails_arrive_through_the_mail_server(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    let server = Server::start("250 OK").await?;
    send_to(server.port, "none").await?;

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
    let from = format!("From: \"{}\" <{SENDER}>", app.config().app.name);
    for (email, to, link) in [
        (&received[0], "ada@example.org", "/verify-email/"),
        (&received[1], "grace@example.org", "/reset-password?"),
    ] {
        assert_eq!(email.from, SENDER);
        assert!(email.data.contains(&from), "{}", email.data);
        assert!(!email.data.contains("geotrove.invalid"), "{}", email.data);
        assert_eq!(email.recipients, [to]);
        assert!(email.text().contains(link), "{}", email.data);
    }

    Ok(())
}

#[laravel::test]
async fn hidden_recipients_get_the_email_without_being_named_in_it(_app: Application) -> laravel::Result<()> {
    let server = Server::start("250 OK").await?;
    send_to(server.port, "none").await?;

    mail::to("ada@example.org")
        .bcc("audit@example.org")
        .send(Message::new().subject("Hello").text(".\nA line that is only a dot."))
        .await?;

    let received = server.received();
    assert_eq!(received[0].recipients, ["ada@example.org", "audit@example.org"]);
    assert!(!received[0].data.contains("audit@example.org"), "{}", received[0].data);
    assert!(received[0].data.contains("A line that is only a dot."));

    Ok(())
}

#[laravel::test]
async fn only_a_lasting_refusal_is_not_tried_again(_app: Application) -> laravel::Result<()> {
    for (answer, refused) in [("550 no such mailbox", true), ("451 try later", false)] {
        let server = Server::start(answer).await?;
        send_to(server.port, "none").await?;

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
    }

    Ok(())
}

#[laravel::test]
async fn no_email_leaves_unencrypted_when_the_server_offers_no_encryption(_app: Application) -> laravel::Result<()> {
    for encryption in ["starttls", "tls"] {
        let server = Server::start("250 OK").await?;
        send_to(server.port, encryption).await?;

        let _error = mail::to("ada@example.org")
            .send(Message::new().subject("Hello").text("Hi"))
            .await
            .unwrap_err();
        assert_eq!(server.received().len(), 0, "{encryption}");
    }

    Ok(())
}

#[laravel::test]
async fn a_server_that_says_nothing_does_not_hold_the_worker(_app: Application) -> laravel::Result<()> {
    // It takes the connection and never speaks, as a server does on port 465 when it is asked for STARTTLS.
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });

    send_to(port, "starttls").await?;
    let send = mail::to("ada@example.org").send(Message::new().subject("Hello").text("Hi"));
    // A queued email's job is cut off after a minute.
    let sent = tokio::time::timeout(Duration::from_secs(45), send).await;
    assert!(sent.is_ok_and(|result| result.is_err()));

    Ok(())
}

#[laravel::test]
async fn the_user_name_and_password_are_given_to_the_server(_app: Application) -> laravel::Result<()> {
    let server = Server::start("250 OK").await?;
    // Not through the settings, because they allow no user name without encryption.
    let to: MailServer = serde_json::from_value(json!({
        "host": "127.0.0.1",
        "port": server.port,
        "encryption": "none",
        "from": SENDER,
    }))?;
    let email = mail::render(Message::new().to("ada@example.org").subject("Hello").text("Hi"))?;
    let credentials = Credentials::new("geotrove".into(), "not-a-real-password".into());
    deliver(&email, &to, Some(credentials)).await?;

    // "\0geotrove\0not-a-real-password" in base64.
    assert_eq!(
        server.sign_ins(),
        ["AUTH PLAIN AGdlb3Ryb3ZlAG5vdC1hLXJlYWwtcGFzc3dvcmQ="]
    );

    Ok(())
}

/// Since when emails fail, and how many attempts did.
async fn mail_fault() -> laravel::Result<Option<String>> {
    db::query!("SELECT message FROM warnings WHERE kind = 'email' AND ended_at IS NULL")
        .scalar()
        .await
}

#[laravel::test]
async fn an_email_that_cannot_be_sent_is_a_warning_until_one_gets_through(_app: Application) -> laravel::Result<()> {
    let send = || mail::to("ada@example.org").send(Message::new().subject("Hello").text("Hi"));
    assert_eq!(mail_fault().await?, None);

    let refusing = Server::start("550 no such mailbox").await?;
    send_to(refusing.port, "none").await?;
    assert!(send().await.is_err());
    assert!(send().await.is_err());
    let fault = mail_fault().await?.unwrap();
    assert!(fault.contains('2'), "{fault}");
    // An address, or what the server said, could name a person.
    assert!(!fault.contains("ada") && !fault.contains("mailbox"), "{fault}");

    let server = Server::start("250 OK").await?;
    send_to(server.port, "none").await?;
    send().await?;
    assert_eq!(mail_fault().await?, None);

    // Counted anew.
    send_to(refusing.port, "none").await?;
    assert!(send().await.is_err());
    assert!(mail_fault().await?.unwrap().starts_with('1'));

    Ok(())
}

#[laravel::test]
async fn a_new_mail_server_gets_the_next_email(app: Application) -> laravel::Result<()> {
    app.command("mail:test ada@example.org").await.assert_exit_code(1);
    let (old, new) = (Server::start("550 no").await?, Server::start("250 OK").await?);

    for (server, code) in [(&old, 1), (&new, 0)] {
        let value = json!({ "host": "127.0.0.1", "port": server.port, "encryption": "none", "from": SENDER });
        app.command_args(["settings:set", "mail_server", &value.to_string()])
            .await
            .assert_successful();
        app.command("mail:test ada@example.org").await.assert_exit_code(code);
    }
    assert_eq!((old.received().len(), new.received().len()), (0, 1));

    Ok(())
}

#[laravel::test]
async fn an_email_from_before_the_settings_is_still_sent(_app: Application) -> laravel::Result<()> {
    let server = Server::start("250 OK").await?;
    send_to(server.port, "none").await?;
    // Emails in the queue hold the name of their mailer and their sender.
    for mailer in ["smtp", "resend"] {
        let old = Message::new().from("old@before.example").subject("Hello").text("Hi");
        mail::mailer(mailer).to("ada@example.org").send(old).await?;
    }

    let received = server.received();
    assert_eq!(received.len(), 2);
    for email in received {
        assert_eq!(email.from, SENDER);
        assert!(!email.data.contains("before.example"), "{}", email.data);
    }
    Ok(())
}

#[laravel::test]
async fn a_mail_server_that_cannot_work_is_refused(app: Application) {
    let host = "mail.institute.example";
    for (value, named) in [
        (json!({ "host": host }), "from"),
        (json!({ "from": SENDER }), "host"),
        (json!({ "host": "", "from": SENDER }), "host"),
        (json!({ "host": " mail.institute.example", "from": SENDER }), "host"),
        (json!({ "host": host, "from": SENDER, "username": "" }), "username"),
        (json!({ "host": host, "from": "institute" }), "mail_server"),
        (json!({ "host": host, "from": "bücher@institute.example" }), "from"),
        (json!({ "host": host, "from": SENDER, "port": 0 }), "mail_server"),
        (json!({ "host": host, "from": SENDER, "encryption": "ssl" }), "ssl"),
        (
            json!({ "host": host, "from": SENDER, "encryption": "none", "username": "geotrove" }),
            "username",
        ),
        (
            json!({ "host": host, "from": SENDER, "password": "not-a-real-password" }),
            "password",
        ),
    ] {
        app.command_args(["settings:set", "mail_server", &value.to_string()])
            .await
            .assert_exit_code(1)
            .assert_error_output_contains(named)
            .assert_error_output_missing("not-a-real-password");
    }
    app.command_args(["settings:set", "mail_server", "{host: mail}"])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("JSON");
}

#[laravel::test]
async fn the_password_is_stored_encrypted_and_never_shown() -> laravel::Result<()> {
    const PASSWORD: &str = "not-a-real-password";
    let app = app::testing::configure().with_env("FEATURE_STORE", "database").create();
    app.scope(async || {
        app.command_args(["settings:set", "mail_password", PASSWORD])
            .await
            .assert_exit_code(1)
            .assert_error_output_missing(PASSWORD);
        // A value that nobody encrypted is refused.
        let flag = feature::find("mail_password").unwrap();
        assert!(feature::activate_with(&flag, json!(PASSWORD)).await.is_err());

        // A user name needs a password.
        set(json!({ "host": "127.0.0.1", "port": 1, "from": SENDER, "username": "geotrove" })).await?;
        app.command("mail:test ada@example.org")
            .await
            .assert_exit_code(1)
            .assert_error_output_contains("mail_password");

        // As after a restore with another APP_KEY. The secret stays, in case the right key comes back.
        let unreadable = json!({ "encrypted": "written with another key" });
        feature::activate_with(&flag, unreadable.clone()).await?;
        app.command("mail:test ada@example.org")
            .await
            .assert_exit_code(1)
            .assert_error_output_contains("another APP_KEY");
        assert_eq!(feature::value(&flag).await?, unreadable);

        feature::activate_with(settings::mail_password, Secret::new(PASSWORD)?).await?;
        let stored: Option<String> = db::query!("SELECT value FROM features WHERE name = 'mail_password'")
            .scalar()
            .await?;
        assert!(stored.is_some_and(|stored| stored.len() > PASSWORD.len() && !stored.contains(PASSWORD)));
        app.command("settings:list")
            .await
            .assert_output_contains("set, not shown")
            .assert_output_missing(PASSWORD);
        assert_eq!(
            feature::value(settings::mail_password).await?.unwrap().reveal()?,
            PASSWORD
        );

        Ok(())
    })
    .await
}
