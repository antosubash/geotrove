//! Where the address and the token are kept. Only the person can read the folder.

use std::fs;
use std::io::{ErrorKind, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
pub struct Login {
    pub server: String,
    pub token: String,
}

fn folder() -> anyhow::Result<PathBuf> {
    let set = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let base = set("XDG_CONFIG_HOME")
        .or_else(|| set("APPDATA"))
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
        .context("there is no home folder to keep the login in")?;

    Ok(base.join("geotrove"))
}

fn login_file() -> anyhow::Result<PathBuf> {
    Ok(folder()?.join("login.json"))
}

/// The address and token to use now. Variables win over what `login` kept, and a kept token is only
/// for the address it was kept with.
pub fn current() -> anyhow::Result<Login> {
    let variable = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    let kept: Option<Login> = read(&login_file()?)?;
    let server = match variable("GEOTROVE_URL") {
        Some(url) => Some(address(&url)?),
        None => kept.as_ref().map(|kept| kept.server.clone()),
    };
    let Some(server) = server else {
        bail!("not logged in: run `geotrove login <address>`, or set GEOTROVE_URL and GEOTROVE_TOKEN");
    };
    let token = match (variable("GEOTROVE_TOKEN"), kept) {
        (Some(token), _) => token,
        (None, Some(kept)) if kept.server == server => kept.token,
        _ => bail!("there is no token for {server}: run `geotrove login {server}`, or set GEOTROVE_TOKEN"),
    };

    Ok(Login { server, token })
}

/// The server's address as it is used. A token never crosses a network in the clear.
pub fn address(text: &str) -> anyhow::Result<String> {
    let text = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&text).context("this is not an address")?;
    let Some(host) = url.host_str() else {
        bail!("this address names no server");
    };
    let this_machine = host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    match url.scheme() {
        "https" => {}
        "http" if this_machine => {}
        _ => bail!("use an https address, or the token could be read on the way"),
    }
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        bail!("give the address alone, such as https://geotrove.example.org");
    }

    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub fn keep(login: &Login) -> anyhow::Result<()> {
    write(&login_file()?, login)
}

pub fn forget() -> anyhow::Result<()> {
    remove(&login_file()?)
}

/// A short name for something that is too long, or not fit, for a file name.
pub fn hashed(text: &str) -> String {
    Sha256::digest(text).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Keeps a second run away from a transfer while the returned file is open. The system lets go of it
/// when the program ends, however it ends. The files are left, because removing one would let two
/// runs hold different locks of the same name.
pub fn lock(what: &str) -> anyhow::Result<fs::File> {
    let locks = folder()?.join("locks");
    fs::create_dir_all(&locks).with_context(|| format!("cannot make {}", locks.display()))?;

    locked(&locks.join(hashed(what)))
}

/// Opens a file, or makes it, and keeps it for this run.
pub fn locked(path: &Path) -> anyhow::Result<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => bail!("another geotrove is already doing this"),
        // Some network file systems cannot lock. A transfer there still works, only without the guard.
        Err(fs::TryLockError::Error(_)) => Ok(file),
    }
}

/// The file of a note that lets an upload continue.
pub fn upload_note(name: &str) -> anyhow::Result<PathBuf> {
    Ok(folder()?.join("uploads").join(format!("{name}.json")))
}

/// `None` also for a file that cannot be understood, which is then written again.
pub fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> anyhow::Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// Writes a file that only the person can read, whole or not at all.
pub fn write(path: &Path, value: &impl Serialize) -> anyhow::Result<()> {
    let folder = path.parent().context("a file needs a folder")?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        builder.mode(0o700);
        options.mode(0o600);
    }
    builder
        .create(folder)
        .with_context(|| format!("cannot make {}", folder.display()))?;
    let new = path.with_extension(format!("{}.new", std::process::id()));
    let written = options
        .open(&new)
        .and_then(|mut file| file.write_all(&serde_json::to_vec(value)?))
        .and_then(|()| fs::rename(&new, path));
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }

    written.with_context(|| format!("cannot write {}", path.display()))
}

pub fn remove(path: &Path) -> anyhow::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_goes_in_the_clear_only_to_this_machine() {
        for (given, used) in [
            ("geotrove.example.org", Some("https://geotrove.example.org")),
            ("https://example.org/geotrove/", Some("https://example.org/geotrove")),
            ("http://localhost:8000", Some("http://localhost:8000")),
            ("http://127.0.0.1:8000/", Some("http://127.0.0.1:8000")),
            ("http://[::1]:8000", Some("http://[::1]:8000")),
            ("http://geotrove.example.org", None),
            ("http://localhost.example.org", None),
            ("http://127.0.0.1.example.org", None),
            ("ftp://localhost", None),
            ("https://ada:secret@example.org", None),
            ("https://example.org?token=1", None),
        ] {
            assert_eq!(address(given).ok().as_deref(), used, "{given}");
        }
    }
}
