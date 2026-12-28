//! See and change the settings. Laravel stores them, but only has a command to delete them.

use std::io::IsTerminal;

use laravel::console::{Console, command};
use laravel::feature::{self, AnyFlag};
use laravel::mail::{self, Message};
use laravel::task;
use serde_json::Value;

use crate::services::language;
use crate::settings;

/// How much of a page of text the commands show.
const LONGEST: usize = 60;

/// Show every setting, its value and what it is for.
#[command("settings:list")]
pub async fn list(console: &mut Console) -> laravel::Result<()> {
    let mut rows = Vec::new();
    for setting in feature::defined() {
        let value = feature::value(&setting).await?;
        rows.push([
            setting.name().to_owned(),
            shown(&setting, &value),
            settings::describe(setting.name()).unwrap_or_default().to_owned(),
        ]);
    }
    console.table(["Setting", "Value", "What it is for"], rows);

    Ok(())
}

/// Change a setting. The app and its workers follow at once, without a restart.
#[command("settings:set")]
pub async fn set(
    /// The name, as `settings:list` shows it.
    name: String,
    /// The new value, such as `2000`, `false` or `{"host": "mail.example.org", …}`. Leave it out for a password:
    /// the command asks for it, or reads it from its input.
    value: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(setting) = find(&name, console) else {
        return Ok(1);
    };
    let text = match (settings::is_secret(&name), value) {
        (true, None) => ask_secret(console).await?,
        (true, Some(_)) => {
            console.error("Leave out the value, or it stays in the history of your shell. The command asks for it.");
            return Ok(1);
        }
        (false, Some(text)) => text,
        (false, None) => {
            console.error("Give the new value too.");
            return Ok(1);
        }
    };

    match settings::store(&setting, &text).await {
        Ok(()) => {
            let value = feature::value(&setting).await?;
            console.success(format!("{name} is now {}.", shown(&setting, &value)));
            Ok(0)
        }
        // The value does not fit. The old one stays.
        Err(error) if error.status() == 422 => {
            console.error(error.to_string());
            Ok(1)
        }
        Err(error) => Err(error),
    }
}

/// Give a setting its default again.
#[command("settings:reset")]
pub async fn reset(
    /// The name, as `settings:list` shows it.
    name: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(setting) = find(&name, console) else {
        return Ok(1);
    };
    settings::reset(&setting).await?;
    let value = feature::value(&setting).await?;
    console.success(format!("{name} is {} again.", shown(&setting, &value)));

    Ok(0)
}

/// Send a short email, to see whether the mail server takes it.
#[command("mail:test")]
pub async fn test_mail(
    /// The email address that gets it.
    email: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    if feature::value(settings::mail_server).await?.is_none() {
        console.error("There is no mail server yet. Set `mail_server` first.");
        return Ok(1);
    }
    let name = &laravel::config().app.name;
    let message = Message::new()
        .subject(format!("Test from {name}"))
        .text(format!("{name} can send email."));

    match mail::to(email.as_str()).send(message).await {
        Ok(_) => {
            console.success(format!("The mail server took the email to {email}."));
            Ok(0)
        }
        Err(error) => {
            let reasons: Vec<_> = error.chain().map(ToString::to_string).collect();
            console.error(format!("The email was not sent: {}", reasons.join(": ")));
            Ok(1)
        }
    }
}

fn find(name: &str, console: &mut Console) -> Option<AnyFlag> {
    let setting = feature::find(name);
    if setting.is_none() {
        console.error(format!("There is no setting {name}. `settings:list` shows them all."));
    }

    setting
}

async fn ask_secret(console: &mut Console) -> laravel::Result<String> {
    if std::io::stdin().is_terminal() {
        return Ok(console.password("The new value").required(true).await?);
    }
    let text = task::spawn_blocking(|| std::io::read_to_string(std::io::stdin())).await??;
    let text = text.trim_end_matches(['\r', '\n']);
    if text.is_empty() {
        return Err(laravel::Error::msg("the input is empty"));
    }

    Ok(text.to_owned())
}

fn shown(setting: &AnyFlag, value: &Value) -> String {
    // The command line is English, whatever language the pages have.
    let Some(text) = language::in_language_of("en", || settings::shown(setting, value)) else {
        return "not set".to_owned();
    };

    // A page of text would tear the table apart.
    let start: String = text.lines().next().unwrap_or_default().chars().take(LONGEST).collect();
    if settings::has_many_lines(setting.name()) && start != text {
        format!("{start} …")
    } else {
        text
    }
}
