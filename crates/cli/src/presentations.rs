//! Maps, stories and dashboards.

use std::path::Path;

use anyhow::{Context, bail};
use clap::{Subcommand, ValueEnum};
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::{self, Api, Failed, Tries};
use crate::commands::{field, line};
use crate::text;
use crate::text::say;

#[derive(Subcommand)]
pub enum Command {
    /// Your drafts, and what is published for you.
    List {
        #[arg(long)]
        json: bool,
    },
    /// What is published, or with `--draft` your draft.
    Show {
        presentation: String,
        /// With `--json`, this is the file that `edit` takes.
        #[arg(long)]
        draft: bool,
        #[arg(long)]
        json: bool,
    },
    /// Start a draft from a file with its content as JSON.
    Create {
        file: std::path::PathBuf,
        #[arg(long, value_enum, default_value_t = Kind::Map)]
        kind: Kind,
    },
    /// Save a changed draft, from the file that `show --draft --json` writes.
    Edit {
        presentation: String,
        file: std::path::PathBuf,
    },
    /// Show the draft to whoever sees the project, after you type the title again.
    Publish {
        presentation: String,
        #[arg(long)]
        project: String,
        /// A note for the reviewer, if someone has to look at it first.
        #[arg(long)]
        note: Option<String>,
    },
    /// End its publishing. The draft stays.
    Unpublish { presentation: String },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Kind {
    Map,
    Story,
    Dashboard,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Story => "story",
            Self::Dashboard => "dashboard",
        }
    }
}

pub async fn run(command: Command) -> anyhow::Result<()> {
    match command {
        Command::List { json } => list(json).await,
        Command::Show {
            presentation,
            draft,
            json,
        } => show(&presentation, draft, json).await,
        Command::Create { file, kind } => create(&file, kind).await,
        Command::Edit { presentation, file } => edit(&presentation, &file).await,
        Command::Publish {
            presentation,
            project,
            note,
        } => publish(&presentation, &project, note).await,
        Command::Unpublish { presentation } => unpublish(&presentation).await,
    }
}

fn path(presentation: &str) -> anyhow::Result<String> {
    Ok(format!("presentations/{}", api::id(presentation)?))
}

async fn list(as_json: bool) -> anyhow::Result<()> {
    let api = Api::current()?;
    let mut all = Vec::new();
    for page in 1.. {
        let mut answer = api.get(&format!("presentations?page={page}")).await?;
        let more = !answer["next_page_url"].is_null();
        match answer["data"].take() {
            Value::Array(found) => all.extend(found),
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
    for found in &all {
        let state = if found["published_at"].is_null() {
            "draft"
        } else {
            "published"
        };
        say!(
            "{}  {}  ({}, {state})",
            field(found, "id"),
            field(found, "title"),
            field(found, "kind")
        );
    }
    if all.is_empty() {
        eprintln!("No maps, stories or dashboards.");
    }

    Ok(())
}

async fn show(presentation: &str, draft: bool, as_json: bool) -> anyhow::Result<()> {
    let mut path = path(presentation)?;
    if draft {
        path.push_str("/draft");
    }
    let shown = Api::current()?.get(&path).await?;
    if as_json {
        say!("{}", text::json(&shown));
        return Ok(());
    }
    say!("Id: {}", field(&shown, "id"));
    say!("Kind: {}", field(&shown, "kind"));
    let content = &shown["content"];
    if content.is_null() {
        eprintln!("Nothing is published. `--draft` shows your draft.");
        return Ok(());
    }
    say!("Title: {}", field(content, "title"));
    if draft {
        say!("Revision: {}", field(&shown, "revision"));
    }
    for (label, name) in [("Layers", "layers"), ("Sections", "sections"), ("Tiles", "tiles")] {
        if let Some(parts) = content[name].as_array().filter(|parts| !parts.is_empty()) {
            say!("{label}: {}", parts.len());
        }
    }
    if let Some(summary) = content["summary"].as_str().filter(|text| !text.is_empty()) {
        say!("\n{}", text::clean_lines(summary));
    }

    Ok(())
}

fn read_json(file: &Path) -> anyhow::Result<Value> {
    let bytes = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;

    serde_json::from_slice(&bytes).with_context(|| format!("{} is not JSON", file.display()))
}

async fn create(file: &Path, kind: Kind) -> anyhow::Result<()> {
    let new = json!({ "kind": kind.name(), "content": read_json(file)? });
    let made = Api::current()?.once(Method::POST, "presentations", &new).await?;
    say!("{}", field(&made, "id"));

    Ok(())
}

async fn edit(presentation: &str, file: &Path) -> anyhow::Result<()> {
    let path = path(presentation)?;
    let draft = read_json(file)?;
    // What readers get leaves out parts, so writing that back would lose them. Only a draft has a revision.
    let (Some(revision), content @ Value::Object(_)) = (draft["revision"].as_i64(), &draft["content"]) else {
        bail!("this is not a draft: take the file that `presentations show --draft --json` writes, and change that");
    };
    if draft["id"]
        .as_str()
        .is_some_and(|id| !id.eq_ignore_ascii_case(presentation))
    {
        bail!("this file is the draft of another one, {}", field(&draft, "id"));
    }
    let change = json!({ "revision": revision, "content": content });
    let api = Api::current()?;
    let draft_path = format!("{path}/draft");
    // The server takes the last change again, so this may be sent again after a break.
    let response = api::retried(async || api::send(api.request(Method::PUT, &draft_path).json(&change)).await).await?;
    let saved = api::body(response).await?;
    say!(
        "Saved as revision {}. Fetch the draft again before you change it further.",
        field(&saved, "revision")
    );

    Ok(())
}

async fn publish(presentation: &str, project: &str, note: Option<String>) -> anyhow::Result<()> {
    let project = api::id(project)?;
    let path = path(presentation)?;
    let api = Api::current()?;
    let draft = api.get(&format!("{path}/draft")).await?;
    let title = field(&draft["content"], "title");
    eprint!("Publish \"{title}\"? Whoever sees the project gets it. Type the title again to confirm: ");
    if line()?.trim() != title.trim() {
        bail!("Nothing was changed.");
    }
    // `review` sends it to the reviewers only if someone has to look at it first.
    let publishing = json!({
        "project": project,
        "revision": draft["revision"],
        "confirmed": true,
        "review": true,
        "review_note": note,
    });
    let done = api.once(Method::POST, &format!("{path}/publish"), &publishing).await?;
    if done["published"] == true {
        say!("Published.");
    } else {
        say!("Sent for review. It waits: everyone gets it once someone has approved it.");
    }

    Ok(())
}

async fn unpublish(presentation: &str) -> anyhow::Result<()> {
    let path = format!("{}/publish", path(presentation)?);
    let api = Api::current()?;
    let mut tries = Tries::new();
    let mut sent_before = false;
    loop {
        match api::send(api.request(Method::DELETE, &path)).await {
            Ok(_) => break,
            // It went through, and only the answer was lost.
            Err(Failed::Refused(refused)) if sent_before && refused.status == 404 => break,
            Err(failed) => tries.failed(failed).await?,
        }
        sent_before = true;
    }
    say!("Taken down.");

    Ok(())
}
