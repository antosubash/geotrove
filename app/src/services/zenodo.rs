//! Reads public records of Zenodo and their files.
//!
//! A person chooses the record, so the server must not be led anywhere else with it. Every address is built here from
//! the number of the record and the name of a file. Links in Zenodo's answers are never used, and a redirect may only
//! lead to Zenodo again.

use std::time::Duration;

use html2text::render::TrivialDecorator;
use laravel::axum::body::Bytes;
use laravel::axum::http::header;
use laravel::container::singleton;
use laravel::http::client::reqwest::Url;
use laravel::http::client::reqwest::redirect::Policy;
use laravel::http::client::{self, Client, StreamedResponse};
use laravel::stream::{Stream, StreamExt};
use laravel::task;
use reqwest_ssrf_guard::Acl;
use serde::Deserialize;

use crate::services::details::{self, strip};

const HOST: &str = "zenodo.org";

/// What every DOI that Zenodo gives out starts with. The number of the record follows.
const DOI_PREFIX: &str = "10.5281/zenodo.";

/// Far more than any record needs, but an answer has to end.
const LONGEST_ANSWER: usize = 8 * 1024 * 1024;

/// How much HTML of a description is read. A dataset keeps far less, and nesting makes reading slow.
const LONGEST_HTML: usize = 50_000;

const MOST_REDIRECTS: usize = 5;

/// Why Zenodo gave no record or file, in words for the person who imports.
#[derive(Debug, thiserror::Error)]
pub enum Trouble {
    /// It would be the same the next time.
    #[error("{0}")]
    Refused(String),
    /// Worth another try later.
    #[error("{0}")]
    Passing(&'static str),
}

const UNREACHABLE: Trouble = Trouble::Passing("Zenodo cannot be reached right now. Try again in a few minutes.");
const BUSY: Trouble = Trouble::Passing("Zenodo is busy right now. Try again in a few minutes.");

fn refused(reason: impl Into<String>) -> Trouble {
    Trouble::Refused(reason.into())
}

/// A public record, with its text as plain text.
#[derive(Debug, PartialEq)]
pub struct Record {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub authors: Vec<String>,
    pub keywords: Vec<String>,
    /// As people write it, such as "CC BY 4.0".
    pub licence: Option<String>,
    pub doi: Option<String>,
    pub files: Vec<File>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub size: i64,
    /// MD5, in lower case.
    pub checksum: String,
}

/// Zenodo's own form of a record, as far as it is used.
#[derive(Deserialize)]
struct Answer {
    id: i64,
    doi: Option<String>,
    metadata: Metadata,
    #[serde(default)]
    files: Vec<AnswerFile>,
}

#[derive(Deserialize)]
struct Metadata {
    title: String,
    description: Option<String>,
    doi: Option<String>,
    access_right: Option<String>,
    #[serde(default)]
    creators: Vec<Creator>,
    #[serde(default)]
    keywords: Vec<String>,
    license: Option<Licence>,
}

#[derive(Deserialize)]
struct Creator {
    name: String,
}

#[derive(Deserialize)]
struct Licence {
    id: String,
}

#[derive(Deserialize)]
struct AnswerFile {
    key: String,
    size: i64,
    checksum: String,
}

pub struct Zenodo {
    http: Client,
}

#[singleton]
async fn zenodo() -> laravel::Result<Zenodo> {
    Ok(Zenodo { http: guarded_client() })
}

/// A client that connects only to public addresses, and only with HTTPS.
pub fn guarded_client() -> Client {
    // Zenodo's name must not lead into the institute's own network either, whoever answers for it.
    let acl = Acl::new().deny_local_network();

    Client::new()
        .user_agent("Geotrove")
        .configure_transport(move |transport| {
            acl.configure(transport)
                // A proxy would look the name up itself, where the check above cannot see it.
                .no_proxy()
                .https_only(true)
                // `open` follows them itself, so that it can look at each one.
                .redirect(Policy::none())
        })
}

impl Zenodo {
    pub async fn record(&self, id: i64) -> Result<Record, Trouble> {
        let answer = self.open(&[&id.to_string()], 0).await?;
        let mut chunks = answer.chunks();
        let mut body = Vec::new();
        while let Some(chunk) = chunks.next().await {
            body.extend_from_slice(&chunk.map_err(unreachable)?);
            if body.len() > LONGEST_ANSWER {
                return Err(refused("This record is too large to read."));
            }
        }

        let answer: Answer = serde_json::from_slice(&body).map_err(|error| {
            tracing::warn!(record = id, %error, "Zenodo's answer has another form than expected");
            refused("Zenodo's answer could not be read.")
        })?;
        task::spawn_blocking(move || Record::from(answer))
            .await
            .map_err(|error| {
                tracing::error!(record = id, %error, "reading a record failed");
                refused("Zenodo's answer could not be read.")
            })?
    }

    /// The bytes of a file from `offset` on, as they arrive.
    pub async fn file(
        &self,
        record: i64,
        name: &str,
        offset: u64,
    ) -> Result<impl Stream<Item = Result<Bytes, client::Error>> + Send + Unpin + use<>, Trouble> {
        let answer = self
            .open(&[&record.to_string(), "files", name, "content"], offset)
            .await?;
        // A server may ignore the wish for a part and send everything.
        let mut unwanted = if answer.status() == 206 { 0 } else { offset };

        Ok(answer.chunks().map(move |chunk| {
            chunk.map(|mut chunk| {
                let skipped = usize::try_from(unwanted).unwrap_or(usize::MAX).min(chunk.len());
                unwanted -= skipped as u64;
                chunk.split_off(skipped)
            })
        }))
    }

    async fn open(&self, path: &[&str], offset: u64) -> Result<StreamedResponse, Trouble> {
        let mut url = Url::parse(&format!("https://{HOST}/api/records")).map_err(|_| elsewhere())?;
        // Encodes slashes and question marks in the name of a file.
        url.path_segments_mut().map_err(|()| elsewhere())?.extend(path);

        for _ in 0..=MOST_REDIRECTS {
            let mut request = self.http.get(url.as_str()).timeout(TIMEOUT);
            if offset > 0 {
                request = request.header(header::RANGE.as_str(), format!("bytes={offset}-"));
            }
            let answer = request.stream().await.map_err(unreachable)?;
            if !answer.redirect() {
                return checked(answer);
            }

            let target = answer.header(header::LOCATION.as_str()).unwrap_or_default();
            url = url.join(target).map_err(|_| elsewhere())?;
            if !is_zenodo(&url) {
                tracing::warn!(host = url.host_str(), "Zenodo leads to another server");
                return Err(elsewhere());
            }
        }

        Err(elsewhere())
    }
}

/// For the first answer, and then for each next piece of it.
const TIMEOUT: Duration = Duration::from_secs(30);

fn is_zenodo(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some(HOST) && url.port().is_none()
}

fn elsewhere() -> Trouble {
    refused("Zenodo leads to another address for this record, which is not allowed.")
}

fn unreachable(error: client::Error) -> Trouble {
    tracing::warn!(%error, "Zenodo cannot be reached");
    UNREACHABLE
}

fn checked(answer: StreamedResponse) -> Result<StreamedResponse, Trouble> {
    match answer.status().as_u16() {
        200 | 206 => Ok(answer),
        401 | 403 => Err(restricted()),
        404 => Err(refused("Zenodo has no public record or file with this address.")),
        410 => Err(refused("This record was removed from Zenodo.")),
        408 | 429 | 500.. => Err(BUSY),
        status => {
            tracing::warn!(status, "Zenodo refuses a request");
            Err(refused("Zenodo did not accept the request."))
        }
    }
}

fn restricted() -> Trouble {
    refused("The files of this record are not public on Zenodo.")
}

impl Record {
    fn from(answer: Answer) -> Result<Self, Trouble> {
        let Answer {
            id,
            doi,
            metadata,
            files,
        } = answer;
        if metadata.access_right.is_some_and(|right| right != "open") {
            return Err(restricted());
        }

        let files = files
            .into_iter()
            .map(|file| {
                let checksum = file.checksum.strip_prefix("md5:").map(str::to_ascii_lowercase);
                match checksum {
                    Some(checksum) if is_md5(&checksum) && file.size >= 0 && !file.key.contains('\0') => Ok(File {
                        name: file.key,
                        size: file.size,
                        checksum,
                    }),
                    _ => Err(refused(
                        "Zenodo gives no usable size and checksum for a file of this record.",
                    )),
                }
            })
            .collect::<Result<_, _>>()?;

        Ok(Self {
            id,
            title: one_line(&metadata.title),
            description: plain(metadata.description.as_deref().unwrap_or_default()),
            authors: lines(metadata.creators.iter().map(|creator| &creator.name)),
            keywords: lines(&metadata.keywords),
            licence: metadata.license.map(|licence| licence_name(&one_line(&licence.id))),
            doi: doi
                .or(metadata.doi)
                .map(|doi| one_line(&doi))
                .filter(|doi| doi.chars().count() <= 255),
            files,
        })
    }

    /// The page for people.
    pub fn url(&self) -> String {
        format!("https://{HOST}/records/{}", self.id)
    }
}

fn is_md5(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The number in the address or the DOI of a record.
pub fn record_id(typed: &str) -> Option<i64> {
    let typed = typed.trim();
    let doi = details::doi(typed);
    let number = match strip(&doi, DOI_PREFIX) {
        Some(number) => number.to_owned(),
        None if typed.bytes().all(|byte| byte.is_ascii_digit()) => typed.to_owned(),
        None => {
            // An address bar may leave out the scheme.
            let url = Url::parse(typed)
                .ok()
                .filter(|url| url.has_host())
                .or_else(|| Url::parse(&format!("https://{typed}")).ok())?;
            let mut path = url.path_segments()?;
            let is_record = matches!(url.scheme(), "http" | "https")
                && url.host_str() == Some(HOST)
                && url.port().is_none()
                // `record` is the older form.
                && matches!(path.next(), Some("records" | "record"));
            path.next().filter(|_| is_record)?.to_owned()
        }
    };

    // `parse` alone would also take a sign.
    number
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| number.parse().ok())
        .flatten()
}

/// Text without its HTML, one line per paragraph or list entry.
fn plain(html: &str) -> String {
    let html = &html[..html.floor_char_boundary(LONGEST_HTML)];
    let text = html2text::config::with_decorator(TrivialDecorator::new())
        // Otherwise each row of a table is filled up to the width of the widest one.
        .raw_mode(true)
        // Wide enough that it breaks no line itself.
        .string_from_read(html.as_bytes(), 1_000_000)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "a description could not be read");
            String::new()
        });

    text.replace('\0', "").trim().to_owned()
}

/// Text that fits on one line of a list and that the database can store.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn lines<T: AsRef<str>>(entries: impl IntoIterator<Item = T>) -> Vec<String> {
    entries
        .into_iter()
        .map(|entry| one_line(entry.as_ref()))
        .filter(|entry| !entry.is_empty())
        .collect()
}

/// Zenodo writes `cc-by-4.0` for what people know as CC BY 4.0. Other names stay as they are.
fn licence_name(id: &str) -> String {
    match id.to_ascii_lowercase().as_str() {
        "cc-zero" | "cc0-1.0" => "CC0 1.0".to_owned(),
        lower => match lower.strip_prefix("cc-").and_then(|rest| rest.rsplit_once('-')) {
            Some((terms, version)) if version.starts_with(|c: char| c.is_ascii_digit()) => {
                format!("CC {} {version}", terms.to_ascii_uppercase())
            }
            _ => id.to_owned(),
        },
    }
}
