//! One dataset with everyone around it, to try the routes of `access-matrix/` on.

use std::collections::BTreeMap;
use std::path::PathBuf;

use app::models::{
    Attachment, DatasetVersion, Grant, ImageReport, ImageState, Invitation, PresentationKind, ProjectAccess,
    ProjectMember, Reason, User,
};
use app::settings;
use laravel::axum::http::{Method, header};
use laravel::feature;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::Value;
use tempfile::TempDir;

use super::levels::{arrange, hold_all_back};
use super::presentations::{AUTHOR, content_with, draft_by, publish_in};
use super::{People, ask_for, group_of, people, photos, project_of, raster, send_for_review, tile_at, user, vector};

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Version {
    Uploading,
    Raster,
    Vector,
    Images,
}

/// Someone with an open invitation to the dataset. Only its owner learns about them.
pub const INVITED: &str = "invited@example.org";

/// An id that nothing has. The same each time, so that a test need not ask for it again.
const MISSING: &str = "01890000-0000-7000-8000-000000000000";

/// One dataset with everyone around it, and what the names in an address stand for.
pub struct World {
    pub people: People,
    values: BTreeMap<&'static str, String>,
    /// What only shows up in the answers of people with access.
    pub private: Vec<String>,
    /// Those of them that belong to the version, which has not been released in every situation.
    pub of_version: Vec<String>,
    /// What of it the draft of the presentation names.
    pub of_draft: Vec<String>,
    /// The browser in which the disabled account was signed in and remembered.
    disabled: TestResponse,
}

impl World {
    pub async fn create(
        app: &Application,
        files: &Files,
        situation: Option<&str>,
        version: Option<Version>,
    ) -> laravel::Result<Self> {
        hold_all_back().await?;
        // Otherwise the registration routes answer nobody.
        feature::activate(settings::open_registration).await?;
        let people = people().await?;
        let disabled = browser_of_disabled(app, &people).await?;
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
        let member = ProjectMember::query()
            .filter(
                ProjectMember::project_id.eq(people.project.id)
                    & ProjectMember::user_id.eq(people.named("former project contributor").id),
            )
            .first_or_fail()
            .await?;
        // Gives access to nothing.
        let group = group_of(&[&people.colleague]).await?;
        // From someone else than the people who try, because its sender can take it back.
        let request = ask_for(dataset, &user().await?).await?;
        // Decided already. The one that waits in some situations is in `reviews.rs`.
        let mut review = send_for_review(dataset, &people.reviewers, None).await?;
        update!(review {
            approved: Some(false),
            answer: Some("Not yet".to_owned()),
        })
        .await?;
        let mut values = BTreeMap::from([
            ("group", group.id.to_string()),
            ("project", people.project.id.to_string()),
            ("member", member.id.to_string()),
            // Two groups cannot have the same one, and the database outlasts each world.
            ("new_name", format!("Team {}", laravel::str::uuid7())),
            ("invitation", invitation.id.to_string()),
            ("dataset", dataset.id.to_string()),
            ("grant", grant.id.to_string()),
            ("request", request.id.to_string()),
            ("review", review.id.to_string()),
            ("number", "1".to_owned()),
            ("size", "small".to_owned()),
            // Of a review that shows nothing. A route with a `version` names one that exists.
            ("part", "wrong".to_owned()),
            ("email", user().await?.email),
            ("id", people.owner.id.to_string()),
            ("hash", "wrong".to_owned()),
            ("token", "wrong".to_owned()),
            // Its own tests cover those that exist.
            ("proposal", laravel::str::uuid7().to_string()),
            ("fallback", "no-such-page".to_owned()),
            ("user", people.colleague.id.to_string()),
            ("name", "upload_limit".to_owned()),
            // No sign-in with an institute account is set up here. Its own tests cover the rest.
            ("provider", "openid".to_owned()),
        ]);
        let mut private = vec![
            dataset.id.to_string(),
            dataset.title.clone(),
            request.id.to_string(),
            review.id.to_string(),
        ];
        let mut of_version = Vec::new();
        let mut of_draft = Vec::new();
        let mut content = json!({ "title": "Rain and harvests" });

        if let Some(version) = version {
            let (version, tile) = match version {
                Version::Images => {
                    let version = photos::archive_of(dataset).await?;
                    let image = photos::photo(&version, "walk.jpg", Some(photos::PLACE)).await?;
                    let mut image = photos::cover(image, &json!([])).await?;
                    // Those who only see the collection get no other.
                    update!(image {
                        state: ImageState::Checked
                    })
                    .await?;
                    let report = create!(ImageReport {
                        dataset_id: dataset.id,
                        image_id: image.id,
                        reason: Reason::Mistake,
                        hides: false,
                    })
                    .await?;
                    values.insert("report", report.id.to_string());
                    private.push(report.id.to_string());
                    values.insert("run", image.current_run_id.unwrap_or_default().to_string());
                    values.insert("image", image.id.to_string());
                    private.push(image.id.to_string());
                    (version, None)
                }
                Version::Uploading => (upload(app, &people).await?, None),
                Version::Raster => (
                    raster::raster_version(app, dataset, &files.raster.1).await?,
                    Some((raster::ZOOM, tile_at(raster::ZOOM, raster::LONGITUDE, raster::LATITUDE))),
                ),
                Version::Vector => {
                    let mut version = vector::vector_version(app, dataset, &files.vector.1).await?;
                    vector::store_features(app, &mut version, &files.features).await?;
                    values.insert("layer", "1".to_owned());
                    values.insert("row", "1".to_owned());
                    (
                        version,
                        Some((vector::ZOOM, tile_at(vector::ZOOM, vector::VIENNA.0, vector::VIENNA.1))),
                    )
                }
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
                of_version.push(attachment.id.to_string());
            }
            if tile.is_some() {
                // The page of a presentation shows none of this to those who cannot open the version.
                let secret = format!("secret-{}", laravel::str::uuid7());
                content = content_with(PresentationKind::Dashboard, version.id, &secret);
                values.insert("part", format!("tile-{secret}"));
                of_draft.extend([version.id.to_string(), secret.clone()]);
                of_version.push(secret);
            }
            of_version.extend([version.id.to_string(), version.original_name.clone()]);
            values.extend([
                ("longitude", raster::LONGITUDE.to_string()),
                ("latitude", raster::LATITUDE.to_string()),
            ]);
            if let Some((z, (x, y))) = tile {
                values.extend([("z", z.to_string()), ("x", x.to_string()), ("y", y.to_string())]);
            }
        }
        let author = people.named(AUTHOR);
        let mut presentation = draft_by(author, PresentationKind::Dashboard, &content).await?;
        publish_in(&mut presentation, &people.project).await?;
        values.insert("presentation", presentation.id.to_string());
        // Another one than that of the dataset, which can be closed to its contributors.
        let own_project = project_of(author, ProjectAccess::Private).await?;
        values.insert("own_project", own_project.id.to_string());
        private.extend(of_version.clone());
        if let Some(situation) = situation {
            arrange(situation, &people).await?;
        }

        Ok(Self {
            people,
            values,
            private,
            of_version,
            of_draft,
            disabled,
        })
    }

    pub fn sender<'a>(&'a self, person: Option<&'a User>) -> Sender<'a> {
        match person {
            // `acting_as` would skip the check that ends the sessions of a disabled account.
            Some(person) if person.disabled_at.is_some() => Sender::Remembered(&self.disabled),
            person => Sender::Browser(person),
        }
    }

    /// `{new_email}` is another address each time, so that two people can register in one world.
    pub fn fill(&self, text: &str) -> String {
        let text = text.replace("{new_email}", &format!("{}@example.org", laravel::str::uuid7()));

        self.values
            .iter()
            .fold(text, |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
    }

    /// The address on this dataset, and the same one with each name in turn standing for something
    /// that does not exist.
    pub fn addresses(&self, uri: &str) -> Vec<String> {
        let mut addresses = vec![self.fill(uri)];
        for name in uri.split('/').filter(|part| part.starts_with('{')) {
            for other in [MISSING, "999999999", "not-an-id"] {
                addresses.push(self.fill(&uri.replace(name, other)));
            }
        }
        for address in &addresses {
            assert!(
                !address.contains('{'),
                "{address}: say in `World::create` in app/tests/support/world.rs what the name in braces stands for, \
                 or give the route a `version` in access-matrix/"
            );
        }

        addresses
    }
}

/// The map-ready copies, made once for all routes.
pub struct Files {
    raster: (TempDir, PathBuf),
    vector: (TempDir, PathBuf),
    features: vector::Searchable,
}

impl Files {
    pub fn make() -> Self {
        Self {
            raster: raster::elevation(),
            vector: vector::cities(),
            features: vector::searchable_cities().expect("the cities as shapes"),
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

/// Signs the disabled account in as if it were not disabled yet.
async fn browser_of_disabled(app: &Application, people: &People) -> laravel::Result<TestResponse> {
    let mut person = people
        .refused
        .iter()
        .find_map(|(_, person)| person.clone().filter(|person| person.disabled_at.is_some()))
        .expect("a disabled account");
    let disabled_at = person.disabled_at;
    update!(person {
        disabled_at: None::<Timestamp>
    })
    .await?;
    let browser = app
        .post("/login")
        .form([
            ("email", person.email.as_str()),
            ("password", "password"),
            ("remember", "true"),
        ])
        .await;
    browser.assert_authenticated();
    let mut person = User::find_or_fail(person.id).await?;
    update!(person {
        disabled_at: disabled_at
    })
    .await?;

    Ok(browser)
}

/// Who sends a request, and how they show it.
#[derive(Clone, Copy)]
pub enum Sender<'a> {
    Browser(Option<&'a User>),
    /// With the cookies that an earlier sign-in left in the browser.
    Remembered(&'a TestResponse),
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
        Sender::Remembered(browser) => request.with_cookies_from(browser).await,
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
        .map(|part| {
            if part.parse::<Uuid>().is_ok() || part.parse::<u64>().is_ok() {
                "{id}"
            } else {
                part
            }
        })
        .collect();

    let errors = if response.session("errors").is_some() {
        " with errors"
    } else {
        ""
    };

    json!(format!("{status} {}{errors}", path.join("/")))
}
