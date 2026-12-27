//! Tries every route as every kind of person. `access-matrix.json` lists what each of them gets.
//!
//! A new route goes into that file, or the build fails. Its key is the method and the address as in
//! `routes/web.rs`. Then comes the answer for each person: a status, or a status and the page that
//! it leads to, plus `with errors` if the form was refused. Two more fields are optional:
//!
//! - `send` is the body of the request.
//! - `version` is what `{version}` stands for: an `uploading`, `raster` or `vector` one.
//!
//! `World::create` holds the value of each `{name}` in an address or a body.
//!
//! The health check at `/up` and the files in `public/` are the same for everyone, and are not in
//! Laravel's list of routes.
mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;

use app::models::{Attachment, Dataset, DatasetVersion, Grant, Invitation, User};
use laravel::axum::http::{Method, header};
use laravel::model::create;
use laravel::queue;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use support::{DECOY, People, comparable, people, raster, tile_at, user, vector, ways_to_ask};
use tempfile::TempDir;

const MATRIX: &str = include_str!("access-matrix.json");

/// What each person gets. A person who is left out is an error.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    guest: Value,
    stranger: Value,
    unverified: Value,
    expired: Value,
    colleague: Value,
    owner: Value,
    send: Option<Value>,
    version: Option<Version>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Version {
    Uploading,
    Raster,
    Vector,
}

fn matrix() -> BTreeMap<String, Route> {
    serde_json::from_str(MATRIX).expect("access-matrix.json lists an answer for every person")
}

/// Every method and address that the app answers, as Laravel itself lists them.
fn routes(app: &Application) -> Vec<String> {
    app.routes()
        .iter()
        .flat_map(|route| {
            // Laravel writes `ANY` for a route that takes every method, but nobody can ask with that.
            let methods: Vec<&str> = if route.methods.iter().any(|method| method == "ANY") {
                vec!["GET", "POST", "PUT", "PATCH", "DELETE"]
            } else {
                route.methods.iter().map(String::as_str).collect()
            };
            let get = methods.contains(&"GET");
            methods
                .into_iter()
                // `every_route_answers_as_listed` asks for it together with `GET`.
                .filter(move |method| !(get && *method == "HEAD"))
                .map(|method| format!("{method} {}{}", route.domain.as_deref().unwrap_or_default(), route.uri))
        })
        .collect()
}

/// What to do about the routes that are in the app or in the matrix, but not in both.
fn differences(app: &Application) -> Vec<String> {
    let (matrix, routes) = (matrix(), routes(app));
    let missing = routes.iter().filter(|route| !matrix.contains_key(*route)).map(|route| {
        format!("`{route}` is not in app/tests/access-matrix.json. Add it there with the answer for each person.")
    });
    let gone = matrix
        .keys()
        .filter(|route| !routes.contains(route))
        .map(|route| format!("`{route}` is no route of the app. Remove it from app/tests/access-matrix.json."));

    missing.chain(gone).collect()
}

#[laravel::test]
fn every_route_is_listed(app: Application) {
    let differences = differences(&app);
    assert!(differences.is_empty(), "\n{}", differences.join("\n"));
}

fn app_with_a_forgotten_route() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/leak", async || "everything");
                route.any("/leak/any", async || "everything");
            });
        })
        .create()
}

#[laravel::test(app = app_with_a_forgotten_route)]
fn a_forgotten_route_is_named(app: Application) {
    let differences = differences(&app);
    for route in ["GET /leak", "GET /leak/any", "POST /leak/any"] {
        let start = format!("`{route}` is not in");
        assert!(
            differences.iter().any(|difference| difference.starts_with(&start)),
            "{route}: {differences:?}"
        );
    }
}

/// The addresses with a name in braces that say nothing about a dataset. All others hide what the
/// name stands for.
const PUBLIC_ADDRESSES: [&str; 2] = ["/{fallback}", "/verify-email/{id}/{hash}"];

/// The dataset in the matrix is private, so no route may even show that it or a part of it exists.
#[test]
fn the_matrix_hides_datasets_and_what_belongs_to_them() {
    for (name, route) in matrix() {
        let (_, address) = name.split_once(' ').expect("a method and an address");
        let hides = address.contains('{') && !PUBLIC_ADDRESSES.contains(&address);
        if hides {
            for (who, answer) in [
                ("guest", &route.guest),
                ("stranger", &route.stranger),
                ("unverified", &route.unverified),
                ("expired", &route.expired),
            ] {
                assert_eq!(
                    *answer,
                    json!(404),
                    "{name} must not exist for: {who}. If it says nothing about a dataset, add it to PUBLIC_ADDRESSES"
                );
            }
            // Otherwise the request is wrong, and the answers of the others prove nothing.
            assert_ne!(route.owner, json!(404), "{name} must work for the owner");
        }
    }
}

/// Someone with an open invitation to the dataset. Only its owner learns about them.
const INVITED: &str = "invited@example.org";

/// One dataset with everyone around it, and what the names in an address stand for.
struct World {
    people: People,
    values: BTreeMap<&'static str, String>,
    /// What only shows up in the answers of people with access.
    private: Vec<String>,
}

impl World {
    async fn create(app: &Application, files: &Files, version: Option<Version>) -> laravel::Result<Self> {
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
            ("email", user().await?.email),
            ("id", people.owner.id.to_string()),
            ("hash", "wrong".to_owned()),
            ("token", "wrong".to_owned()),
            ("fallback", "no-such-page".to_owned()),
        ]);
        let mut private = vec![dataset.id.to_string(), dataset.title.clone()];

        if let Some(version) = version {
            let (version, tile) = match version {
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

        Ok(Self {
            people,
            values,
            private,
        })
    }

    /// Everyone, with those who may change something last.
    fn everyone<'a>(&'a self, route: &'a Route) -> Vec<(&'static str, Option<&'a User>, &'a Value)> {
        let mut everyone: Vec<_> = self
            .people
            .refused
            .iter()
            .map(|(who, person)| {
                let answer = match *who {
                    "guest" => &route.guest,
                    "stranger" => &route.stranger,
                    "unverified account" => &route.unverified,
                    "colleague with an expired grant" => &route.expired,
                    other => panic!("access-matrix.json has no answer for: {other}"),
                };
                (*who, person.as_ref(), answer)
            })
            .collect();
        everyone.push(("colleague", Some(&self.people.colleague), &route.colleague));
        everyone.push(("owner", Some(&self.people.owner), &route.owner));

        everyone
    }

    fn fill(&self, text: &str) -> String {
        self.values.iter().fold(text.to_owned(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
    }

    /// The address on this dataset, and the same one with each name in turn standing for something
    /// that does not exist.
    fn addresses(&self, uri: &str) -> Vec<String> {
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
                "{address}: say in `World::create` in app/tests/access_matrix.rs what the name in braces stands for, \
                 or give the route a `version` in access-matrix.json"
            );
        }

        addresses
    }
}

/// The map-ready copies, made once for all routes.
struct Files {
    raster: (TempDir, PathBuf),
    vector: (TempDir, PathBuf),
}

/// An upload whose only part has arrived.
async fn upload(app: &Application, people: &People) -> laravel::Result<DatasetVersion> {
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

const PART: &str = "part";

/// Sends one request. A text in `body` goes out as it is, and anything else as JSON.
async fn ask(
    app: &Application,
    method: &Method,
    address: &str,
    headers: &[(&str, String)],
    body: Option<&Value>,
    person: Option<&User>,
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
    match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    }
}

/// The answer as the matrix writes it: a status, where a redirect leads to, and whether that page
/// says what was wrong with the form.
fn answer(app: &Application, response: &TestResponse) -> Value {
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

#[laravel::test]
async fn every_route_answers_as_listed(app: Application) -> laravel::Result<()> {
    // Nothing converts here.
    let _queue = queue::fake();
    let files = Files {
        raster: raster::elevation(),
        vector: vector::cities(),
    };
    let ways = ways_to_ask(&app).await;
    let mut wrong = Vec::new();

    for (name, route) in matrix() {
        let (method, uri) = name.split_once(' ').expect("a method and an address");
        let method: Method = method.parse().expect("a method");
        let world = World::create(&app, &files, route.version).await?;
        let body = route
            .send
            .as_ref()
            .map(|body| serde_json::from_str::<Value>(&world.fill(&body.to_string())))
            .transpose()?;
        let addresses = world.addresses(uri);
        let address = &addresses[0];

        for (who, person, expected) in world.everyone(&route) {
            // Otherwise the limits on how often someone may ask would answer.
            app.travel(1.minutes());
            let others: Vec<String> = Dataset::query()
                .filter(Dataset::id.ne(world.people.dataset.id))
                .get()
                .await?
                .iter()
                .map(|dataset| dataset.id.to_string())
                .collect();

            if method == Method::GET {
                let head = answer(&app, &ask(&app, &Method::HEAD, address, &ways[0], None, person).await);
                // Some handlers of Laravel refuse `HEAD` for everyone, which tells nobody anything.
                if head != *expected && head != json!(405) {
                    wrong.push(format!("{name} as {who}: {head} for HEAD instead of {expected}"));
                }
            }
            let response = ask(&app, &method, address, &ways[0], body.as_ref(), person).await;
            let got = answer(&app, &response);
            if got != *expected {
                wrong.push(format!("{name} as {who}: {got} instead of {expected}"));
                continue;
            }

            if got == json!(404) {
                // Someone who guesses must not learn from any answer whether they are right. A wrong
                // form must not answer differently either.
                for headers in &ways {
                    for body in [body.as_ref(), None] {
                        app.travel(1.minutes());
                        let mut answers = Vec::new();
                        for address in &addresses {
                            let response = ask(&app, &method, address, headers, body, person).await;
                            if response.status() != 404 {
                                wrong.push(format!("{name} as {who}: {} for {address}", response.status()));
                            }
                            answers.push(comparable(&response, address));
                        }
                        if answers.iter().any(|answer| *answer != answers[0]) {
                            wrong.push(format!(
                                "{name} as {who}: a hidden and a missing one answer differently, asked with {headers:?}"
                            ));
                        }
                    }
                }
            } else {
                let text = response.text();
                let may_see = [&world.people.colleague, &world.people.owner]
                    .iter()
                    .any(|allowed| person.is_some_and(|person| person.id == allowed.id));
                // Only the owner learns who else has access, but everyone sees their own name and address.
                let others_with_access: Vec<_> = world
                    .everyone(&route)
                    .into_iter()
                    .filter(|(other, ..)| who != "owner" && *other != who)
                    .filter_map(|(other, user, _)| Some((other, user?)))
                    // The page of a dataset names its owner.
                    .flat_map(|(other, user)| [Some(&user.email), (other != "owner").then_some(&user.name)])
                    .flatten()
                    .cloned()
                    .chain((who != "owner").then(|| INVITED.to_owned()))
                    .collect();
                let decoy = [DECOY.to_owned()];
                let mut hidden = others
                    .iter()
                    .chain(&decoy)
                    .chain(&others_with_access)
                    .chain(world.private.iter().filter(|_| !may_see));
                if let Some(secret) = hidden.find(|secret| text.contains(secret.as_str())) {
                    wrong.push(format!(
                        "{name} as {who}: the answer shows {secret}, which is hidden from them"
                    ));
                }
            }
        }
    }

    assert!(
        wrong.is_empty(),
        "\nThese answers differ from app/tests/access-matrix.json:\n{}",
        wrong.join("\n")
    );

    Ok(())
}
