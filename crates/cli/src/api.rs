//! Requests to the API, sent again after a break.

use std::fmt;
use std::time::Duration;

use anyhow::{Context, bail};
use reqwest::header::{AUTHORIZATION, HeaderValue, RETRY_AFTER};
use reqwest::{Method, RequestBuilder, Response, StatusCode, redirect};
use serde_json::Value;

use crate::config::{self, Login};

/// How long a request without a large body may take.
const ANSWER: Duration = Duration::from_secs(120);
/// How often in a row a request is tried before the program gives up.
const TRIES: u32 = 6;

/// What the server answered instead of doing it.
#[derive(Debug)]
pub struct Refused {
    pub status: StatusCode,
    message: String,
}

impl fmt::Display for Refused {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.message)
    }
}

impl std::error::Error for Refused {}

pub fn status_of(error: &anyhow::Error) -> Option<u16> {
    error.downcast_ref::<Refused>().map(|refused| refused.status.as_u16())
}

pub struct Api {
    http: reqwest::Client,
    pub server: String,
}

impl Api {
    pub fn current() -> anyhow::Result<Self> {
        Self::new(config::current()?)
    }

    pub fn new(login: Login) -> anyhow::Result<Self> {
        let mut bearer = HeaderValue::from_str(&format!("Bearer {}", login.token.trim()))
            // Never the value itself: it is a secret.
            .map_err(|_| anyhow::anyhow!("this is not a token"))?;
        bearer.set_sensitive(true);
        let http = reqwest::Client::builder()
            .default_headers([(AUTHORIZATION, bearer)].into_iter().collect())
            .user_agent(concat!("geotrove/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(30))
            // A redirect could lead the token elsewhere.
            .redirect(redirect::Policy::none())
            .build()?;

        Ok(Self {
            http,
            server: login.server,
        })
    }

    /// A request that gives up when no answer comes. A call with more to send sets a longer limit.
    pub fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.endless(method, path).timeout(ANSWER)
    }

    /// Without a limit for the whole request, for a file of any size. The caller watches for silence.
    pub fn endless(&self, method: Method, path: &str) -> RequestBuilder {
        self.http.request(method, format!("{}/api/{path}", self.server))
    }

    pub async fn get(&self, path: &str) -> anyhow::Result<Value> {
        let response = retried(|| async { send(self.request(Method::GET, path)).await }).await?;

        body(response).await
    }

    /// Sends a change that may not be repeated, because it would happen twice. Only a request that the
    /// server turned away for coming too often is sent again.
    pub async fn once(&self, method: Method, path: &str, json: &Value) -> anyhow::Result<Value> {
        loop {
            let request = self.request(method.clone(), path).json(json);
            match send(request).await {
                Ok(response) => return body(response).await,
                Err(Failed::Wait(seconds)) => wait(seconds).await,
                // The server may have done it before the answer was lost.
                Err(Failed::Broke(error)) if status_of(&error).is_none() && !never_sent(&error) => {
                    return Err(error.context("the answer was lost, so look whether it happened before you try again"));
                }
                Err(Failed::Broke(error)) => return Err(error),
                Err(Failed::Refused(error)) => return Err(error.into()),
            }
        }
    }

    /// Every entry of a list that comes in pages.
    pub async fn all(&self, path: &str) -> anyhow::Result<Vec<Value>> {
        let mut all = Vec::new();
        for page in 1.. {
            // Not the address the server gives: the token only goes to the one the person named.
            let mut answer = self.get(&format!("{path}?page={page}")).await?;
            let more = !answer["next_page_url"].is_null();
            match answer["data"].take() {
                Value::Array(entries) => all.extend(entries),
                _ => bail!("the answer is not from a Geotrove API: check the address"),
            }
            if !more {
                break;
            }
        }

        Ok(all)
    }

    /// Deletes what the caller has just seen to be there, so that a later “not found” means that it is gone.
    pub async fn delete(&self, path: &str) -> anyhow::Result<()> {
        let mut tries = Tries::new();
        let mut sent_before = false;
        loop {
            match send(self.request(Method::DELETE, path)).await {
                Ok(_) => return Ok(()),
                // It went through, and only the answer was lost.
                Err(Failed::Refused(refused)) if sent_before && refused.status == 404 => return Ok(()),
                Err(failed) => tries.failed(failed).await?,
            }
            sent_before = true;
        }
    }

    /// The server's page number `page` of the datasets.
    pub async fn datasets(&self, page: u64) -> anyhow::Result<Value> {
        self.get(&format!("datasets?page={page}")).await
    }
}

fn never_sent(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_connect)
    })
}

/// Why a request did not succeed.
pub enum Failed {
    /// Too many requests. Seconds to wait.
    Wait(u64),
    /// Something on the way, so the same request may work now.
    Broke(anyhow::Error),
    Refused(Refused),
}

pub async fn send(request: RequestBuilder) -> Result<Response, Failed> {
    let response = request
        .send()
        .await
        .map_err(|error| Failed::Broke(anyhow::Error::new(error).context("cannot reach the server")))?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        let seconds = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok()?.parse().ok());
        return Err(Failed::Wait(seconds.unwrap_or(10)));
    }

    let refused = refused(response).await;
    // 400 is what a part that broke off on the way gets.
    if status.is_server_error() || status == StatusCode::BAD_REQUEST {
        Err(Failed::Broke(refused.into()))
    } else {
        Err(Failed::Refused(refused))
    }
}

async fn refused(response: Response) -> Refused {
    let status = response.status();
    let answer: Value = response.json().await.unwrap_or_default();
    let fields: Vec<&str> = answer["errors"]
        .as_object()
        .into_iter()
        .flat_map(|errors| errors.values())
        .flat_map(|messages| messages.as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let message = match (status.as_u16(), answer["message"].as_str()) {
        (401, _) => "the server refused the token: it is unknown or has ended".to_owned(),
        (403, Some(reason)) if !reason.is_empty() => format!("this token may not do that: {reason}"),
        (403, _) => "this token may not do that".to_owned(),
        (404, _) => "there is no such thing, or you may not do this with it".to_owned(),
        _ if !fields.is_empty() => fields.join(" "),
        (_, Some(message)) if !message.is_empty() => message.to_owned(),
        _ => format!("the server answered {status}"),
    };

    Refused { status, message }
}

/// Tries until it works, the server says no, or it has broken off too often in a row.
pub async fn retried<T, F>(mut attempt: F) -> anyhow::Result<T>
where
    F: AsyncFnMut() -> Result<T, Failed>,
{
    let mut tries = Tries::new();
    loop {
        match attempt().await {
            Ok(done) => return Ok(done),
            Err(failed) => tries.failed(failed).await?,
        }
    }
}

/// Counts the breaks in a row.
pub struct Tries {
    broke: u32,
    waited: u32,
}

impl Tries {
    pub fn new() -> Self {
        Self { broke: 0, waited: 0 }
    }

    /// Something arrived, so the next break counts as the first.
    pub fn progressed(&mut self) {
        *self = Self::new();
    }

    /// Waits before the next try, or gives the error back when there is none.
    pub async fn failed(&mut self, failed: Failed) -> anyhow::Result<()> {
        match failed {
            Failed::Wait(seconds) if self.waited < 30 => {
                self.waited += 1;
                wait(seconds).await;
            }
            Failed::Wait(_) => bail!("the server keeps asking to wait: try again later"),
            Failed::Broke(error) => {
                self.broke += 1;
                if self.broke >= TRIES {
                    return Err(error);
                }
                tokio::time::sleep(Duration::from_secs(1 << (self.broke - 1))).await;
            }
            Failed::Refused(refused) => return Err(refused.into()),
        }

        Ok(())
    }
}

async fn wait(seconds: u64) {
    let seconds = seconds.clamp(1, 3600);
    eprintln!("Too many requests. Waiting {seconds} seconds.");
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

/// The JSON of an answer. An empty one is `null`.
pub async fn body(response: Response) -> anyhow::Result<Value> {
    let bytes = response.bytes().await.context("the answer broke off")?;
    if bytes.is_empty() {
        return Ok(Value::Null);
    }

    serde_json::from_slice(&bytes).context("the answer is not from a Geotrove API: check the address")
}

/// An id as it may stand in an address: nothing that could name another route.
pub fn id(text: &str) -> anyhow::Result<&str> {
    let is_uuid = text.len() == 36 && text.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if !is_uuid {
        bail!("`{text}` is not an id, such as `geotrove list` shows");
    }

    Ok(text)
}
