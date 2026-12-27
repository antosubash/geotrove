//! One dataset with everyone around it, to try the routes of `access-matrix.json` on.

use std::collections::BTreeMap;
use std::path::PathBuf;

use app::models::{Attachment, DatasetVersion, Grant, Invitation, User};
use laravel::axum::http::{Method, header};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use tempfile::TempDir;

use super::levels::arrange;
use super::{People, people, photos, raster, tile_at, user, vector};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Version {
    Uploading,
    Raster,
    Vector,
    Images,
}

/// Someone with an open invitation to the dataset. Only its owner learns about them.
pub const INVITED: &str = "invited@example.org";

/// One dataset with everyone around it, and what the names in an address stand for.
pub struct World {
    pub people: People,
    values: BTreeMap<&'static str, String>,
    /// What only shows up in the answers of people with access.
    pub private: Vec<String>,
}

impl World {
    pub async fn create(
        app: &Application,
        files: &Files,
        situation: Option<&str>,
        version: Option<Version>,
    ) -> laravel::Result<Self> {
        let people = people().await?;
        let dataset = &people.dataset;
        let grant = Grant::query()
            .filter(Grant::dataset_id.eq(dataset.id) & Grant::user_id.eq(people.colleague.id))
            .first_or_fail()
            .await?;
        let invitation = create!(Invitation {
            dataset_id: dataset.id,
            email: INVITED,
            token_hash: laravel::str::uuid7().to_string(),
            expires_at: laravel::now().plus(1.days()),
        })
        .await?;
        let mut values = BTreeMap::from([
            ("invitation", invitation.id.to_string()),
            ("dataset", dataset.id.to_string()),
            ("grant", grant.id.to_string()),
            ("number", "1".to_owned()),
            ("size", "small".to_owned()),
            ("email", user().await?.email),
            ("new_email", format!("{}@example.org", laravel::str::uuid7())),
            ("id", people.owner.id.to_string()),
            ("hash", "wrong".to_owned()),
            ("token", "wrong".to_owned()),
            ("fallback", "no-such-page".to_owned()),
            // No sign-in with an institute account is set up here. Its own tests cover the rest.
            ("provider", "openid".to_owned()),
        ]);
        let mut private = vec![dataset.id.to_string(), dataset.title.clone()];

        if let Some(version) = version {
            let (version, tile) = match version {
                Version::Images => {
                    let version = photos::archive_of(dataset).await?;
                    let image = photos::photo(&version, "walk.jpg", Some(photos::PLACE)).await?;
                    values.insert("image", image.id.to_string());
                    private.push(image.id.to_string());
                    (version, None)
                }
                Version::Uploading => (upload(app, &people).await?, None),
                Version::Raster => (
                    raster::raster_version(app, dataset, &files.raster.1).await?,
                    Some((raster::ZOOM, tile_at(raster::ZOOM, raster::LONGITUDE, raster::LATITUDE))),
                ),
                Version::Vector => (
                    vector::vector_version(app, dataset, &files.vector.1).await?,
                    Some((vector::ZOOM, tile_at(vector::ZOOM, vector::VIENNA.0, vector::VIENNA.1))),
                ),
            };
            values.insert("version", version.id.to_string());
            // An upload has no attachments.
            if tile.is_some() {
                let attachment = create!(Attachment {
                    version_id: version.id,
                    name: "legend.txt",
                    size_bytes: version.size_bytes,
                    checksum: "",
                    // Any stored file will do.
                    key: version.original_key.clone(),
                })
                .await?;
                values.insert("attachment", attachment.id.to_string());
                private.push(attachment.id.to_string());
            }
            private.push(version.id.to_string());
            if let Some((z, (x, y))) = tile {
                values.extend([("z", z.to_string()), ("x", x.to_string()), ("y", y.to_string())]);
            }
        }
        if let Some(situation) = situation {
            arrange(situation, dataset).await?;
        }

        Ok(Self {
            people,
            values,
            private,
        })
    }

    pub fn fill(&self, text: &str) -> String {
        self.values.iter().fold(text.to_owned(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
    }

    /// The address on this dataset, and the same one with each name in turn standing for something
    /// that does not exist.
    pub fn addresses(&self, uri: &str) -> Vec<String> {
        let missing = laravel::str::uuid7().to_string();
        let mut addresses = vec![self.fill(uri)];
        for name in uri.split('/').filter(|part| part.starts_with('{')) {
            for other in [&missing, "999999999", "not-an-id"] {
                addresses.push(self.fill(&uri.replace(name, other)));
            }
        }
        for address in &addresses {
            assert!(
                !address.contains('{'),
                "{address}: say in `World::create` in app/tests/support/world.rs what the name in braces stands for, \
                 or give the route a `version` in access-matrix.json"
            );
        }

        addresses
    }
}

/// The map-ready copies, made once for all routes.
pub struct Files {
    raster: (TempDir, PathBuf),
    vector: (TempDir, PathBuf),
}

impl Files {
    pub fn make() -> Self {
        Self {
            raster: raster::elevation(),
            vector: vector::cities(),
        }
    }
}

/// An upload whose only part has arrived.
pub async fn upload(app: &Application, people: &People) -> laravel::Result<DatasetVersion> {
    app.post(format!("/datasets/{}/versions", people.dataset.id))
        .json(json!({ "name": "snow.tif", "size": PART.len() }))
        .acting_as(&people.owner)
        .await
        .assert_ok();
    let version = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(people.dataset.id))
        .first_or_fail()
        .await?;
    app.put(format!("/versions/{}/parts/1", version.id))
        .header("content-length", PART.len().to_string())
        .body(PART)
        .acting_as(&people.owner)
        .await
        .assert_no_content();

    Ok(version)
}

pub const PART: &str = "part";

/// Who sends a request, and how they show it.
#[derive(Clone, Copy)]
pub enum Sender<'a> {
    Browser(Option<&'a User>),
    Token(&'a str),
}

/// Sends one request. A text in `body` goes out as it is, and anything else as JSON.
pub async fn ask(
    app: &Application,
    method: &Method,
    address: &str,
    headers: &[(&str, String)],
    body: Option<&Value>,
    sender: Sender<'_>,
) -> TestResponse {
    let mut request = app.request(method.clone(), address);
    request = match body {
        Some(Value::String(text)) => request
            .header("content-length", text.len().to_string())
            .body(text.clone()),
        Some(body) => request.json(body),
        None => request,
    };
    for (name, value) in headers {
        request = request.header(name, value);
    }
    match sender {
        Sender::Browser(Some(person)) => request.acting_as(person).await,
        Sender::Browser(None) => request.await,
        Sender::Token(secret) => request.token(secret).await,
    }
}

/// The answer as the matrix writes it: a status, where a redirect leads to, and whether that page
/// says what was wrong with the form.
pub fn answer(app: &Application, response: &TestResponse) -> Value {
    let status = response.status().as_u16();
    let Some(location) = response.headers().get(header::LOCATION) else {
        return json!(status);
    };
    let location = String::from_utf8_lossy(location.as_bytes()).into_owned();
    let path = location
        .strip_prefix(app.config().app.url.as_str())
        .unwrap_or(&location);
    let path: Vec<_> = path
        .split('/')
        .map(|part| if part.parse::<Uuid>().is_ok() { "{id}" } else { part })
        .collect();

    let errors = if response.session("errors").is_some() {
        " with errors"
    } else {
        ""
    };

    json!(format!("{status} {}{errors}", path.join("/")))
}
