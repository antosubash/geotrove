//! Everything but sending and fetching files.

use std::io::{BufRead, IsTerminal};

use anyhow::{Context, bail};
use reqwest::Method;
use serde_json::{Map, Value, json};

use crate::api::{self, Api, Failed, Tries};
use crate::config::{self, Login};
use crate::text;
use crate::text::say;
use crate::upload;

pub async fn login(address: &str) -> anyhow::Result<()> {
    let server = config::address(address)?;
    let token = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("Token: ")?
    } else {
        line()?
    };
    let login = Login {
        server,
        token: token.trim().to_owned(),
    };
    if login.token.is_empty() {
        bail!("no token was given: create one under Access tokens in the app");
    }
    // A wrong token or address shows now, not at the next command.
    Api::new(Login {
        server: login.server.clone(),
        token: login.token.clone(),
    })?
    .datasets(1)
    .await?;
    config::keep(&login)?;
    say!("Logged in to {}.", login.server);

    Ok(())
}

pub async fn list(as_json: bool) -> anyhow::Result<()> {
    let api = Api::current()?;
    let mut all = Vec::new();
    for page in 1.. {
        // Not the address the server gives: the token only goes to the one the person named.
        let mut answer = api.datasets(page).await?;
        let more = !answer["next_page_url"].is_null();
        match answer["data"].take() {
            Value::Array(datasets) => all.extend(datasets),
            _ => bail!("the answer is not from a Geotrove API: check the address"),
        }
        if !more {
            break;
        }
    }

    if as_json {
        say!("{}", text::json(&Value::Array(all)));
        return Ok(());
    }
    for dataset in &all {
        say!(
            "{}  {}  ({}, {})",
            field(dataset, "id"),
            field(dataset, "title"),
            field(dataset, "licence"),
            field(dataset, "owner")
        );
    }
    if all.is_empty() {
        eprintln!("No datasets.");
    }

    Ok(())
}

pub async fn show(dataset: &str, as_json: bool) -> anyhow::Result<()> {
    let shown = Api::current()?.get(&format!("datasets/{}", api::id(dataset)?)).await?;
    if as_json {
        say!("{}", text::json(&shown));
    } else {
        print_dataset(&shown);
    }

    Ok(())
}

pub async fn edit(
    dataset: &str,
    title: Option<String>,
    description: Option<String>,
    licence: Option<String>,
) -> anyhow::Result<()> {
    let changes: Map<String, Value> = [("title", title), ("description", description), ("licence", licence)]
        .into_iter()
        .filter_map(|(name, value)| Some((name.to_owned(), Value::from(value?))))
        .collect();
    let api = Api::current()?;
    let path = format!("datasets/{}", api::id(dataset)?);
    // Sending the same change again does no harm.
    let response = api::retried(async || api::send(api.request(Method::PATCH, &path).json(&changes)).await).await?;
    print_dataset(&api::body(response).await?);

    Ok(())
}

pub async fn status(version: &str, as_json: bool) -> anyhow::Result<()> {
    let status = Api::current()?.get(&format!("versions/{}", api::id(version)?)).await?;
    if as_json {
        say!("{}", text::json(&status));
    } else {
        say!("{}", field(&status, "status"));
        upload::mention_release(&status);
        if status["failure_reason"].is_string() {
            say!("{}", field(&status, "failure_reason"));
        }
    }

    Ok(())
}

pub async fn release(version: &str) -> anyhow::Result<()> {
    let api = Api::current()?;
    let path = format!("versions/{}/release", api::id(version)?);
    // Releasing it again changes nothing.
    let response = api::retried(async || api::send(api.request(Method::POST, &path)).await).await?;
    let released = api::body(response).await?;
    say!(
        "Released version {}, {}.",
        field(&released, "number"),
        field(&released, "name")
    );

    Ok(())
}

pub async fn grants(dataset: &str, as_json: bool) -> anyhow::Result<()> {
    let grants = Api::current()?
        .get(&format!("datasets/{}/grants", api::id(dataset)?))
        .await?;
    if as_json {
        say!("{}", text::json(&grants));
    } else {
        print_grants(&grants);
    }

    Ok(())
}

pub async fn share(dataset: &str, email: &str, until: Option<jiff::civil::Date>, editor: bool) -> anyhow::Result<()> {
    let api = Api::current()?;
    let path = format!("datasets/{}", api::id(dataset)?);
    let title = field(&api.get(&path).await?, "title");
    let role = if editor { "editor" } else { "viewer" };
    let mut grant = json!({ "email": email, "role": role });
    if let Some(day) = until {
        // The end of that day where the person is.
        let end = day.at(23, 59, 59, 0).to_zoned_datetime(jiff::tz::TimeZone::system())?;
        grant["expires_at"] = end.timestamp().to_string().into();
    }
    confirm(
        &format!("Share \"{title}\" with {} as {role}?", text::clean(email)),
        email,
    )?;
    let grants = api.once(Method::POST, &format!("{path}/grants"), &grant).await?;
    print_grants(&grants);

    Ok(())
}

pub async fn unshare(dataset: &str, email: &str) -> anyhow::Result<()> {
    let api = Api::current()?;
    let path = format!("datasets/{}", api::id(dataset)?);
    let title = field(&api.get(&path).await?, "title");
    let grants = api.get(&format!("{path}/grants")).await?;
    let grant = grants
        .as_array()
        .into_iter()
        .flatten()
        .find(|grant| {
            grant["email"]
                .as_str()
                .is_some_and(|has| has.eq_ignore_ascii_case(email))
        })
        .and_then(|grant| grant["id"].as_u64())
        .context("the dataset is not shared with this address")?;
    confirm(
        &format!("End the access of {} to \"{title}\"?", text::clean(email)),
        email,
    )?;

    let mut tries = Tries::new();
    let mut sent_before = false;
    loop {
        match api::send(api.request(Method::DELETE, &format!("{path}/grants/{grant}"))).await {
            Ok(_) => break,
            // It went through, and only the answer was lost.
            Err(Failed::Refused(refused)) if sent_before && refused.status == 404 => break,
            Err(failed) => tries.failed(failed).await?,
        }
        sent_before = true;
    }
    say!("Removed. Someone who also has access through a group or a project keeps that.");

    Ok(())
}

/// Sharing cannot be taken back once someone has downloaded, so the address is typed twice.
fn confirm(question: &str, email: &str) -> anyhow::Result<()> {
    eprint!("{question} Type the address again to confirm: ");
    if !line()?.trim().eq_ignore_ascii_case(email.trim()) {
        bail!("Nothing was changed.");
    }

    Ok(())
}

pub fn line() -> anyhow::Result<String> {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;

    Ok(line)
}

/// A field of an answer, ready to print.
pub fn field(value: &Value, name: &str) -> String {
    match &value[name] {
        Value::Null => String::new(),
        Value::String(text) => text::clean(text),
        Value::Array(entries) => {
            let entries: Vec<_> = entries.iter().filter_map(Value::as_str).map(text::clean).collect();
            entries.join(", ")
        }
        other => text::clean(&other.to_string()),
    }
}

fn print_dataset(dataset: &Value) {
    for (label, name) in [
        ("Id", "id"),
        ("Title", "title"),
        ("Licence", "licence"),
        ("Owner", "owner"),
        ("Keywords", "keywords"),
        ("Authors", "authors"),
        ("Covers from", "covers_from"),
        ("Covers to", "covers_to"),
        ("Source", "source_url"),
        ("DOI", "source_doi"),
    ] {
        let value = field(dataset, name);
        if !value.is_empty() {
            say!("{label}: {value}");
        }
    }
    let withdrawn = &dataset["withdrawn"];
    if !withdrawn.is_null() {
        say!("Withdrawn: {}", field(withdrawn, "reason"));
    }
    let version = &dataset["version"];
    if !version.is_null() {
        say!(
            "Version {}: {}, {} bytes, {}",
            field(version, "number"),
            field(version, "name"),
            field(version, "size_bytes"),
            field(version, "status")
        );
    }
    if let Some(description) = dataset["description"].as_str().filter(|text| !text.is_empty()) {
        say!("\n{}", text::clean_lines(description));
    }
}

fn print_grants(grants: &Value) {
    let grants = grants.as_array().map(Vec::as_slice).unwrap_or_default();
    for grant in grants {
        let until = field(grant, "expires_at");
        let until = if until.is_empty() {
            until
        } else {
            format!("  until {until}")
        };
        // Only a person has an address.
        let who = if grant["email"].is_null() {
            "group".to_owned()
        } else {
            field(grant, "email")
        };
        say!("{who}  {}  {}{until}", field(grant, "name"), field(grant, "role"));
    }
    if grants.is_empty() {
        eprintln!("Shared with nobody.");
    }
}
