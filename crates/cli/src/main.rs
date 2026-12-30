//! `geotrove`, the command line tool for people and scripts. It only talks to the API, so the app
//! decides every right.

mod api;
mod commands;
mod config;
mod download;
mod presentations;
mod text;
mod upload;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "geotrove",
    version,
    about = "Find, upload, download and share datasets on a Geotrove server."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Keep the address and a token. The token is asked for, or read from a pipe.
    Login {
        /// Such as https://geotrove.example.org
        address: String,
    },
    /// Forget the address and the token.
    Logout,
    /// Every dataset that the token can open.
    List {
        #[arg(long)]
        json: bool,
    },
    /// A dataset's details and its newest released version.
    Show {
        dataset: String,
        #[arg(long)]
        json: bool,
    },
    /// Change a dataset's title, description or licence.
    Edit {
        dataset: String,
        #[command(flatten)]
        changes: Changes,
    },
    /// Send a file in parts. The same command continues after a break.
    Upload(upload::Upload),
    /// How an upload and its conversion are going.
    Status {
        version: String,
        #[arg(long)]
        json: bool,
    },
    /// Give a corrected file to everyone who can open the dataset.
    Release { version: String },
    /// Fetch the original of the newest version. The same command continues after a break.
    Download {
        dataset: String,
        /// The file to write, or a folder. The name of the original by default.
        #[arg(long)]
        to: Option<PathBuf>,
        /// Replace the file if it exists.
        #[arg(long)]
        force: bool,
    },
    /// Who a dataset is shared with.
    Grants {
        dataset: String,
        #[arg(long)]
        json: bool,
    },
    /// Share a dataset, after you type the address again.
    Share {
        dataset: String,
        email: String,
        /// The last day of the access, such as 2027-01-31.
        #[arg(long)]
        until: Option<jiff::civil::Date>,
        /// Let them also change the dataset, and upload and release files.
        #[arg(long)]
        editor: bool,
    },
    /// End someone's access, after you type the address again.
    Unshare { dataset: String, email: String },
    /// Maps, stories and dashboards.
    #[command(subcommand)]
    Presentations(presentations::Command),
}

#[derive(Args)]
#[group(required = true, multiple = true)]
struct Changes {
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    description: Option<String>,
    #[arg(long)]
    licence: Option<String>,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(Cli::parse().command).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // An error may quote the server.
            eprintln!("geotrove: {}", text::clean(&format!("{error:#}")));
            ExitCode::FAILURE
        }
    }
}

async fn run(command: Command) -> anyhow::Result<()> {
    match command {
        Command::Login { address } => commands::login(&address).await,
        Command::Logout => config::forget(),
        Command::List { json } => commands::list(json).await,
        Command::Show { dataset, json } => commands::show(&dataset, json).await,
        Command::Edit { dataset, changes } => {
            commands::edit(&dataset, changes.title, changes.description, changes.licence).await
        }
        Command::Upload(upload) => upload::run(upload).await,
        Command::Status { version, json } => commands::status(&version, json).await,
        Command::Release { version } => commands::release(&version).await,
        Command::Download { dataset, to, force } => download::run(&dataset, to, force).await,
        Command::Grants { dataset, json } => commands::grants(&dataset, json).await,
        Command::Share {
            dataset,
            email,
            until,
            editor,
        } => commands::share(&dataset, &email, until, editor).await,
        Command::Unshare { dataset, email } => commands::unshare(&dataset, &email).await,
        Command::Presentations(command) => presentations::run(command).await,
    }
}
