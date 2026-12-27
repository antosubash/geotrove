//! The app on a real port, a proxy that breaks connections, and the program as a person runs it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use app::models::User;
use app::services::tokens::{self, Holder};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;

/// Jobs stay in the queue, because no converter runs here.
pub fn application() -> Application {
    app::testing::configure()
        .with_env("QUEUE_CONNECTION", "database")
        .create()
}

/// Serves the app on a port of this machine. Answers with its address.
pub async fn serve(app: &Application) -> laravel::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = format!("http://{}", listener.local_addr()?);
    let router = app.clone().into_router();
    tokio::spawn(async move { laravel::axum::serve(listener, router).await });

    Ok(address)
}

pub async fn person(email: &str) -> laravel::Result<User> {
    let mut user = create!(User {
        name: "Ada Lovelace",
        email: email,
        password: "password",
    })
    .await?;
    update!(user {
        email_verified_at: Some::<laravel::time::Timestamp>(laravel::now().into())
    })
    .await?;

    Ok(user)
}

pub async fn script_token(user: &User) -> laravel::Result<String> {
    Ok(tokens::issue(user, "test", Holder::Script, true, 1)
        .await?
        .plain_text()
        .to_owned())
}

/// What the proxy does to the bytes it passes on. Both counts start at zero and only grow.
#[derive(Default)]
pub struct Traffic {
    /// From the program to the app, and back.
    pub up: AtomicU64,
    pub down: AtomicU64,
    /// Nothing more is passed on once `up` or `down` reaches this. 0 is no limit.
    pub stop_up_at: AtomicU64,
    pub stop_down_at: AtomicU64,
    /// The next connection to reach this many bytes, up or down, is closed, once. 0 is never.
    pub cut_up_at: AtomicU64,
    pub cut_down_at: AtomicU64,
}

impl Traffic {
    pub fn set(value: &AtomicU64, to: u64) {
        value.store(to, Ordering::SeqCst);
    }

    pub fn get(value: &AtomicU64) -> u64 {
        value.load(Ordering::SeqCst)
    }
}

pub async fn proxy(server: &str, traffic: Arc<Traffic>) -> laravel::Result<String> {
    let server = server.trim_start_matches("http://").to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = format!("http://{}", listener.local_addr()?);

    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let (server, traffic) = (server.clone(), traffic.clone());
            tokio::spawn(async move {
                let server = TcpStream::connect(server).await?;
                let (from_client, to_client) = client.into_split();
                let (from_server, to_server) = server.into_split();
                // Either side ending, also by a cut, closes both.
                tokio::select! {
                    done = pass(from_client, to_server, &traffic.up, &traffic.stop_up_at, &traffic.cut_up_at) => done,
                    done = pass(from_server, to_client, &traffic.down, &traffic.stop_down_at, &traffic.cut_down_at) => done,
                }
            });
        }
    });

    Ok(address)
}

async fn pass(
    mut from: impl AsyncReadExt + Unpin,
    mut to: impl AsyncWriteExt + Unpin,
    total: &AtomicU64,
    stop_at: &AtomicU64,
    cut_at: &AtomicU64,
) -> std::io::Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = from.read(&mut buffer).await?;
        if read == 0 {
            return Ok(());
        }
        let now = total.fetch_add(read as u64, Ordering::SeqCst) + read as u64;
        let stop = Traffic::get(stop_at);
        if stop != 0 && now >= stop {
            std::future::pending::<()>().await;
        }
        let cut = Traffic::get(cut_at);
        if cut != 0
            && now >= cut
            && cut_at
                .compare_exchange(cut, 0, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            return Ok(());
        }
        to.write_all(&buffer[..read]).await?;
    }
}

/// A person's machine: their configuration folder and the folder they work in.
pub struct Machine {
    pub home: TempDir,
}

impl Machine {
    pub fn new() -> laravel::Result<Self> {
        Ok(Self { home: TempDir::new()? })
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_geotrove"));
        command
            .args(args)
            .current_dir(self.home.path())
            .env_clear()
            .env("HOME", self.home.path())
            .env("XDG_CONFIG_HOME", self.path("config"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    /// Runs the program with `input` on its standard input.
    pub async fn run_with(&self, args: &[&str], input: &str) -> laravel::Result<Ran> {
        let mut child = self.command(args).spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            // It may end without reading.
            let _ = stdin.write_all(input.as_bytes()).await;
        }
        let output = tokio::time::timeout(Duration::from_secs(120), child.wait_with_output()).await??;

        Ok(Ran::from(output))
    }

    pub async fn run(&self, args: &[&str]) -> laravel::Result<Ran> {
        self.run_with(args, "").await
    }

    /// Runs the program until the proxy has passed on `bytes` of `counter`, then kills it.
    pub async fn run_and_kill(&self, args: &[&str], counter: &AtomicU64, bytes: u64) -> laravel::Result<()> {
        let mut child = self.command(args).spawn()?;
        tokio::time::timeout(Duration::from_secs(120), async {
            while Traffic::get(counter) < bytes {
                assert!(child.try_wait()?.is_none(), "the program ended before the break");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Ok::<_, std::io::Error>(())
        })
        .await??;
        child.kill().await?;

        Ok(())
    }
}

pub struct Ran {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Ran {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    #[track_caller]
    pub fn ok(self) -> Self {
        assert_eq!(self.code, Some(0), "out: {}\nerr: {}", self.out, self.err);
        self
    }

    #[track_caller]
    pub fn failed(self, says: &str) -> Self {
        assert_eq!(self.code, Some(1), "out: {}\nerr: {}", self.out, self.err);
        assert!(self.err.contains(says), "err: {}", self.err);
        self
    }
}

/// A file whose bytes show their place, so that a piece in the wrong spot is noticed.
pub fn numbered_file(path: &Path, size: usize) -> std::io::Result<Vec<u8>> {
    let bytes: Vec<u8> = (0..size as u32 / 4 + 1).flat_map(u32::to_le_bytes).take(size).collect();
    std::fs::write(path, &bytes)?;
    Ok(bytes)
}
