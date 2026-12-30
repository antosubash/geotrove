//! Tries every route in every situation of a dataset, as every kind of person.
//!
//! The files in `access-matrix/` list the routes, one file for each feature, so that two pull
//! requests seldom change the same one. A new route goes into the file of its feature, or into a new
//! file for a new feature, or the build fails. A route may be listed only once. Its
//! key is the method and the address as in `routes/web.rs`. `right` says what a person needs:
//!
//! - `find`, `see`, `edit` or `manage` for a route about a dataset. `answer` is what people with that right
//!   get. Everyone else gets 404.
//! - `see_project` or `manage_project` for a route about a project, in the same way. `access-projects.json` says who has
//!   that right.
//! - `see_presentation`, `take_down_presentation` or `write_presentation` for a route about a map, a story or a
//!   dashboard, in the same way. `access-presentations.json` says who has that right. With a `version`, it holds parts from
//!   the dataset, and only those who see that find them in an answer. `of_project_owner` is what the owner of the
//!   project gets, if that differs from the author's `answer`. `about_part` is true for an address that names one of
//!   those parts, so that nobody gets it who may not open the version, nor anyone while that is withdrawn.
//! - `administer` for the administration screens, in the same way.
//! - `none` for any other route. `guest`, `unverified` and `verified` are the answers for someone
//!   without an account, with an unconfirmed address, and with a confirmed one. A disabled account
//!   counts as a guest.
//!
//! An answer is a status, or a status and the page that it leads to, plus `with errors` if the form
//! was refused. More fields are optional:
//!
//! - `public` is true if a name in braces in the address says nothing about a dataset. All other such
//!   addresses hide what the name stands for, so they need a right. It is also true for a proposal of an assistant,
//!   which one person can open whatever rights others have to its dataset. `proposals.rs` checks who that is. The same
//!   holds for a request for access that someone takes back, in `access_requests.rs`, for the decision about a review, in
//!   `reviews.rs`, and for the draft that a reviewer reads, in `presentation_reviews.rs`.
//! - `send` is the body of the request.
//! - `upload` is true for the routes that an assistant needs only the right to upload for, or to have created the
//!   dataset, before the owner lets assistants read it.
//! - `version` is what `{version}` stands for: an `uploading`, `raster` or `vector` one. With
//!   `images` the dataset is a collection, which no administrator can open, and `{image}` is a checked photo in it.
//! - `withdrawn` is what people who see the dataset but may not edit it get while the version is withdrawn, if that
//!   differs from `answer`. While it is not released, they get 404 on every route with a `version` but `images`.
//! - `released_only` is true for an address that holds only the newest released version, so that nobody gets it while
//!   that one is withdrawn or there is none, also not those who may edit the dataset.
//! - `as_guest` is true for an address that gives everyone what a guest gets, whatever right they have themselves.
//! - `deleted` is what administrators get once the dataset in the address is deleted, if that differs from `answer`.
//! - `finds` is true for a route with the right `none` that also names datasets which the person can only find.
//! - `token` is what everyone with a token gets from a route with the right `none`, if not the answer for them.
//!
//! Every route of the API, and `/mcp`, also names the `scope` that a token needs for it. With a token, 401 and 403
//! come before any dataset is looked up, so they are the same for every address.
//! `access-assistants.json` says which right an AI assistant has. `mcp_access.rs` tries the tools behind `/mcp`.
//!
//! `World::create` in `support/world.rs` holds the value of each `{name}` in an address or a body.
//!
//! The right of each person comes from `access-levels.json`, which `support/levels.rs` explains.
//!
//! The health check at `/up` and the files in `public/` are the same for everyone, and are not in
//! Laravel's list of routes.
mod support;

use std::collections::{BTreeMap, HashMap};
use std::fs;

use app::models::{Dataset, User};
use app::services::asking::{Answer, Asker};
use app::services::drafts::{Draft, Drafter};
use app::services::tokens::{self, Holder};
use app::settings::{self, AiAddress, AiModel, AiProvider};
use laravel::ai::Agent;
use laravel::auth::MustVerifyEmail;
use laravel::axum::http::Method;
use laravel::feature;
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use support::assistants::{arrange_for_assistants, assistant_levels};
use support::levels::{
    DELETED, OPENED, Right, UNRELEASED, UNRELEASED_IN_REVIEW, WITHDRAWN, levels, project_in, project_levels,
};
use support::presentations::{AUTHOR, Reading, presentation_levels, published_in};
use support::world::{Files, INVITED, Sender, Version, World, answer, ask};
use support::{DECOY, comparable, ways_to_ask};

const MATRIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/access-matrix");

#[derive(Deserialize)]
#[serde(tag = "right", rename_all = "snake_case")]
enum Route {
    None(Open),
    Find(Guarded),
    See(Guarded),
    Edit(Guarded),
    Manage(Guarded),
    SeeProject(Guarded),
    ManageProject(Guarded),
    SeePresentation(Guarded),
    TakeDownPresentation(Guarded),
    WritePresentation(Guarded),
    Administer(Guarded),
}

/// A route that is not about a dataset.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    #[serde(default)]
    public: bool,
    guest: Value,
    unverified: Value,
    verified: Value,
    send: Option<Value>,
    scope: Option<Scope>,
    token: Option<Value>,
    #[serde(default)]
    finds: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Guarded {
    answer: Value,
    send: Option<Value>,
    version: Option<Version>,
    scope: Option<Scope>,
    #[serde(default)]
    upload: bool,
    withdrawn: Option<Value>,
    #[serde(default)]
    released_only: bool,
    deleted: Option<Value>,
    #[serde(default)]
    as_guest: bool,
    of_project_owner: Option<Value>,
    #[serde(default)]
    about_part: bool,
}

/// What a token must be allowed to do.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scope {
    Read,
    Write,
    Share,
}

impl Route {
    fn guarded(&self) -> Option<(Right, &Guarded)> {
        match self {
            Self::None(_)
            | Self::SeeProject(_)
            | Self::ManageProject(_)
            | Self::SeePresentation(_)
            | Self::TakeDownPresentation(_)
            | Self::WritePresentation(_)
            | Self::Administer(_) => None,
            Self::Find(route) => Some((Right::Find, route)),
            Self::See(route) => Some((Right::See, route)),
            Self::Edit(route) => Some((Right::Edit, route)),
            Self::Manage(route) => Some((Right::Manage, route)),
        }
    }

    /// Whether the address gives everyone what a guest gets.
    fn is_as_guest(&self) -> bool {
        let guarded = self.guarded().map(|(_, route)| route);
        let about_presentation = self.guarded_presentation().map(|(_, route)| route);

        guarded.or(about_presentation).is_some_and(|route| route.as_guest)
    }

    fn is_public(&self) -> bool {
        matches!(self, Self::None(route) if route.public)
    }

    /// Whether it names datasets that the person can only find.
    fn names_found(&self) -> bool {
        match self {
            Self::None(route) => route.finds,
            route => matches!(route, Self::Find(_)),
        }
    }

    /// The same for a route about a project.
    fn guarded_project(&self) -> Option<(Right, &Guarded)> {
        match self {
            Self::SeeProject(route) => Some((Right::See, route)),
            Self::ManageProject(route) => Some((Right::Manage, route)),
            _ => None,
        }
    }

    /// The same for a route about a presentation.
    fn guarded_presentation(&self) -> Option<(Reading, &Guarded)> {
        match self {
            Self::SeePresentation(route) => Some((Reading::See, route)),
            Self::TakeDownPresentation(route) => Some((Reading::TakeDown, route)),
            Self::WritePresentation(route) => Some((Reading::Write, route)),
            _ => None,
        }
    }

    fn send(&self) -> Option<&Value> {
        match self {
            Self::None(route) => route.send.as_ref(),
            Self::Find(route)
            | Self::See(route)
            | Self::Edit(route)
            | Self::Manage(route)
            | Self::SeeProject(route)
            | Self::ManageProject(route)
            | Self::SeePresentation(route)
            | Self::TakeDownPresentation(route)
            | Self::WritePresentation(route)
            | Self::Administer(route) => route.send.as_ref(),
        }
    }

    fn scope(&self) -> Option<Scope> {
        match self {
            Self::None(route) => route.scope,
            Self::Find(route)
            | Self::See(route)
            | Self::Edit(route)
            | Self::Manage(route)
            | Self::SeeProject(route)
            | Self::ManageProject(route)
            | Self::SeePresentation(route)
            | Self::TakeDownPresentation(route)
            | Self::WritePresentation(route)
            | Self::Administer(route) => route.scope,
        }
    }

    fn version(&self) -> Option<Version> {
        match self {
            Self::Administer(route) => route.version,
            _ => match self.guarded_presentation() {
                Some((_, route)) => route.version,
                None => self.guarded().and_then(|(_, route)| route.version),
            },
        }
    }

    /// What someone with this right to the presentation gets from a route about one.
    fn answer_about_presentation(&self, has: Reading) -> Option<Value> {
        let (needs, route) = self.guarded_presentation()?;
        let answer = match &route.of_project_owner {
            Some(answer) if has == Reading::TakeDown => answer,
            _ => &route.answer,
        };

        Some(if has >= needs { answer.clone() } else { json!(404) })
    }

    /// Whether the address names a part of a presentation that this person does not get, whatever they get of the rest.
    fn hides_part(&self, who: &str, has: Right, situation: &str) -> bool {
        let is_about_part = self.guarded_presentation().is_some_and(|(_, route)| route.about_part);
        let needs = if is_unreleased(situation) && !(situation == UNRELEASED_IN_REVIEW && who == "reviewer") {
            Right::Edit
        } else {
            Right::See
        };

        is_about_part && (has < needs || situation == WITHDRAWN)
    }

    fn answer_for(&self, (who, person): (&str, Option<&User>), has: Right, situation: &str) -> Value {
        // An archive of photos never waits.
        let waits = self.version().is_some_and(|version| version != Version::Images);
        let is_unreleased = is_unreleased(situation);
        // Whoever may see the dataset then only reviews it.
        let reviews = situation == UNRELEASED_IN_REVIEW && who == "reviewer";
        if is_unreleased && has == Right::See && !reviews && waits {
            return json!(404);
        }
        if let Some((_, route)) = self.guarded()
            && route.released_only
            && (situation == WITHDRAWN || is_unreleased)
        {
            return json!(404);
        }
        if let Some((
            _,
            Guarded {
                withdrawn: Some(refusal),
                ..
            },
        )) = self.guarded()
            && situation == WITHDRAWN
            && has == Right::See
        {
            return refusal.clone();
        }
        match self {
            Self::None(route) => match person {
                None => route.guest.clone(),
                Some(person) if person.disabled_at.is_some() => route.guest.clone(),
                Some(person) if person.has_verified_email() => route.verified.clone(),
                Some(_) => route.unverified.clone(),
            },
            Self::Find(route) if has >= Right::Find => route.answer.clone(),
            Self::See(route) | Self::SeeProject(route) if has >= Right::See => route.answer.clone(),
            Self::Edit(route) if has >= Right::Edit => route.answer.clone(),
            Self::Manage(route) | Self::ManageProject(route) if has >= Right::Manage => route.answer.clone(),
            Self::Administer(route) if person.is_some_and(|person| person.is_admin) => {
                let deleted = route.deleted.as_ref().filter(|_| situation == DELETED);
                deleted.unwrap_or(&route.answer).clone()
            }
            _ => json!(404),
        }
    }
}

/// Whether only those who may edit the dataset learn of its version, and whoever reviews it.
fn is_unreleased(situation: &str) -> bool {
    situation == UNRELEASED || situation == UNRELEASED_IN_REVIEW
}

/// The routes of all files in `access-matrix/`.
fn matrix() -> BTreeMap<String, Route> {
    let files = fs::read_dir(MATRIX).expect("app/tests/access-matrix").map(|entry| {
        let path = entry.expect("a file").path();
        let text = fs::read_to_string(&path).expect("a file that can be read");
        (path.display().to_string(), text)
    });
    merge(files)
}

/// Puts together the routes of files, each with its name. Two files that list the same route would
/// hide one of the two answers.
fn merge(files: impl Iterator<Item = (String, String)>) -> BTreeMap<String, Route> {
    let mut all = BTreeMap::new();
    for (file, text) in files {
        let routes: BTreeMap<String, Route> = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{file} names a right and its answers for every route: {error}"));
        for (name, route) in routes {
            assert!(
                all.insert(name.clone(), route).is_none(),
                "`{name}` is listed twice, the second time in {file}"
            );
        }
    }

    all
}

#[test]
#[should_panic(expected = "`GET /` is listed twice, the second time in b.json")]
fn a_route_listed_in_two_files_is_refused() {
    let routes = r#"{ "GET /": { "right": "none", "guest": 200, "unverified": 200, "verified": 200 } }"#;
    merge(
        ["a.json", "b.json"]
            .into_iter()
            .map(|file| (file.to_owned(), routes.to_owned())),
    );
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
                // `routes_answer_as_listed` asks for it together with `GET`.
                .filter(move |method| !(get && *method == "HEAD"))
                .map(|method| format!("{method} {}{}", route.domain.as_deref().unwrap_or_default(), route.uri))
        })
        .collect()
}

/// What to do about the routes that are in the app or in the matrix, but not in both.
fn differences(app: &Application) -> Vec<String> {
    let (matrix, routes) = (matrix(), routes(app));
    let missing = routes.iter().filter(|route| !matrix.contains_key(*route)).map(|route| {
        format!(
            "`{route}` is not in app/tests/access-matrix/. Add it to the file of its feature, with the right it needs and its answer."
        )
    });
    let gone = matrix
        .keys()
        .filter(|route| !routes.contains(route))
        .map(|route| format!("`{route}` is no route of the app. Remove it from app/tests/access-matrix/."));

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

#[test]
fn every_route_about_a_dataset_needs_a_right() {
    for (name, route) in matrix() {
        let (_, address) = name.split_once(' ').expect("a method and an address");
        assert!(
            !route.is_public() || address.contains('{'),
            "{name}: `public` is only for an address with a name in braces"
        );
        let hides = address.contains('{') && !route.is_public() && !address.starts_with("/admin");
        assert_eq!(
            hides,
            route.guarded().is_some() || route.guarded_project().is_some() || route.guarded_presentation().is_some(),
            "{name} needs the right to a dataset, a project or a presentation, unless it is marked `public`"
        );
        let administers = matches!(route, Route::Administer(_));
        assert_eq!(
            address.starts_with("/admin"),
            administers,
            "{name}: the administration screens, and nothing else, need `administer`"
        );
        let about_presentation = route.guarded_presentation().map(|(_, route)| route);
        let about_others = route.guarded().or(route.guarded_project()).map(|(_, route)| route);
        if let Some(route) = about_presentation.or(about_others) {
            // Otherwise the request is wrong, and the answers of the others prove nothing.
            assert_ne!(route.answer, json!(404), "{name} must work for those with the right");
        }
    }
}

#[test]
fn every_route_of_the_api_names_a_scope() {
    for (name, route) in matrix() {
        let needs_one = (name.contains(" /api/") && name != "GET /api/{fallback}") || name.ends_with(" /mcp");
        assert_eq!(needs_one, route.scope().is_some(), "{name}");
    }
}

#[test]
fn a_route_without_a_right_is_refused() {
    let refused = |route: Value| serde_json::from_value::<Route>(route).is_err();

    assert!(!refused(json!({ "right": "see", "answer": 200 })));
    assert!(refused(json!({ "answer": 200 })));
    assert!(refused(json!({ "right": "see" })));
    assert!(refused(json!({ "right": "see", "answer": 200, "guest": 200 })));
    assert!(refused(json!({ "right": "none", "guest": 200, "verified": 200 })));
}

/// Makes a test for each share of the routes, so that they run at the same time. Many small ones also take less time in
/// total: a test keeps all its rows until it ends, and every question gets slower with them.
macro_rules! shares {
    ($($name:ident: $share:literal,)*) => {
        const SHARES: usize = [$($share),*].len();

        $(
            #[laravel::test]
            async fn $name(app: Application) -> laravel::Result<()> {
                routes_answer_as_listed(app, $share).await
            }
        )*
    };
}

shares! {
    every_route_answers_as_listed_1: 0,
    every_route_answers_as_listed_2: 1,
    every_route_answers_as_listed_3: 2,
    every_route_answers_as_listed_4: 3,
    every_route_answers_as_listed_5: 4,
    every_route_answers_as_listed_6: 5,
    every_route_answers_as_listed_7: 6,
    every_route_answers_as_listed_8: 7,
    every_route_answers_as_listed_9: 8,
    every_route_answers_as_listed_10: 9,
    every_route_answers_as_listed_11: 10,
    every_route_answers_as_listed_12: 11,
    every_route_answers_as_listed_13: 12,
    every_route_answers_as_listed_14: 13,
    every_route_answers_as_listed_15: 14,
    every_route_answers_as_listed_16: 15,
    every_route_answers_as_listed_17: 16,
    every_route_answers_as_listed_18: 17,
    every_route_answers_as_listed_19: 18,
    every_route_answers_as_listed_20: 19,
    every_route_answers_as_listed_21: 20,
    every_route_answers_as_listed_22: 21,
    every_route_answers_as_listed_23: 22,
    every_route_answers_as_listed_24: 23,
    every_route_answers_as_listed_25: 24,
    every_route_answers_as_listed_26: 25,
    every_route_answers_as_listed_27: 26,
    every_route_answers_as_listed_28: 27,
    every_route_answers_as_listed_29: 28,
    every_route_answers_as_listed_30: 29,
    every_route_answers_as_listed_31: 30,
    every_route_answers_as_listed_32: 31,
    every_route_answers_as_listed_33: 32,
    every_route_answers_as_listed_34: 33,
    every_route_answers_as_listed_35: 34,
    every_route_answers_as_listed_36: 35,
    every_route_answers_as_listed_37: 36,
    every_route_answers_as_listed_38: 37,
    every_route_answers_as_listed_39: 38,
    every_route_answers_as_listed_40: 39,
    every_route_answers_as_listed_41: 40,
    every_route_answers_as_listed_42: 41,
    every_route_answers_as_listed_43: 42,
    every_route_answers_as_listed_44: 43,
    every_route_answers_as_listed_45: 44,
    every_route_answers_as_listed_46: 45,
    every_route_answers_as_listed_47: 46,
    every_route_answers_as_listed_48: 47,
}

/// Whether `people` in `support/mod.rs` puts this person into the project.
fn in_project(who: &str) -> bool {
    [
        "project member",
        "project contributor",
        "former project contributor",
        "unverified account",
        "disabled account with a grant",
    ]
    .contains(&who)
}

/// Every page names the account of whoever asks, which is another one in each world. It also counts the reports,
/// the requests for access and the reviews that wait for them, whatever the address: none do once their dataset is deleted.
fn without_account(answer: Vec<String>) -> Vec<String> {
    let cut = |part: String| match part.split_once("\"auth\":{\"user\":{") {
        Some((before, after)) => {
            let (_, after) = after.split_once('}').expect("the end of the account");
            format!("{before}{after}")
        }
        None => part,
    };
    let cut_count = |part: String, name: &str| match part.split_once(name) {
        Some((before, after)) => format!("{before}{}", after.trim_start_matches(|c: char| c.is_ascii_digit())),
        None => part,
    };
    let cut_counts = |part: String| {
        ["\"reports_waiting\":", "\"requests_waiting\":", "\"reviews_waiting\":"]
            .into_iter()
            .fold(part, cut_count)
    };

    answer.into_iter().map(cut).map(cut_counts).collect()
}

async fn routes_answer_as_listed(app: Application, share: usize) -> laravel::Result<()> {
    // Nothing converts here.
    let _queue = queue::fake();
    // It is for a day, and all guests here share a network. A minute between two requests fills up the other limits.
    feature::deactivate(settings::guest_reports_per_day).await?;
    feature::deactivate(settings::guest_access_requests_per_day).await?;
    // For the drafts of details. An institute's own server may learn about every dataset, so only access decides.
    let _answers = Drafter::fake().reply_with(|_| Draft {
        title: "Snow".into(),
        description: "Snow.".into(),
        keywords: vec!["snow".into()],
    });
    let _filters = Asker::fake().reply_with(|_| Answer {
        words: "snow".into(),
        ..Answer::default()
    });
    let address = AiAddress::try_from("http://ollama/v1".to_owned()).expect("an address");
    feature::activate_with(settings::ai_provider, AiProvider::Compatible).await?;
    feature::activate_with(settings::ai_address, address).await?;
    feature::activate_with(
        settings::ai_model,
        AiModel::try_from("small".to_owned()).expect("a model"),
    )
    .await?;
    feature::activate(settings::ai_in_house).await?;
    let files = Files::make();
    let ways = ways_to_ask(&app).await;
    let mut wrong = Vec::new();
    let (matrix, levels, project_levels) = (matrix(), levels(), project_levels());
    let presentation_levels = presentation_levels();

    // What does not exist answers the same in every situation, so each person asks for it only once in each way, with a
    // body and without. An address that also names something of a world is different in each, so it is asked for again.
    let mut known: HashMap<_, Vec<String>> = HashMap::new();

    for ((situation, rights), (route_name, route)) in levels.iter().flat_map(|level| {
        matrix
            .iter()
            .skip(share)
            .step_by(SHARES)
            .map(move |route| (level, route))
    }) {
        let (method, uri) = route_name.split_once(' ').expect("a method and an address");
        let name = format!("{route_name} ({situation})");
        let method: Method = method.parse().expect("a method");
        let mut world = World::create(&app, &files, Some(situation), route.version()).await?;
        let mut has_changed = false;
        let names: Vec<_> = world.people.everyone().iter().map(|(who, _)| *who).collect();

        for who in names {
            // Two people may change the same thing, and the second would find it changed already.
            let administers = matches!(route, Route::Administer(_)) && who.ends_with("administrator");
            let about_presentation = route.guarded_presentation().is_some();
            // The person whose rights count at this address.
            let asker = if route.is_as_guest() { "guest" } else { who };
            let reading = if about_presentation {
                presentation_levels[published_in(situation)][asker]
            } else {
                Reading::None
            };
            let may_change = rights[who] >= Right::Edit || administers || reading >= Reading::TakeDown;
            if has_changed && may_change {
                world = World::create(&app, &files, Some(situation), route.version()).await?;
                has_changed = false;
            }
            let person = world.people.find(who);
            let addresses = world.addresses(uri);
            let address = &addresses[0];
            let right = if situation == OPENED && who == "administrator" && route.version() == Some(Version::Images) {
                // Nobody opens a collection by giving a reason.
                Right::None
            } else {
                rights[asker]
            };
            let to_project = project_levels[project_in(situation)][who];
            let body = body_of(&world, route);
            let has = if route.guarded_project().is_some() {
                to_project
            } else {
                right
            };
            let expected = if route.hides_part(who, right, situation) {
                json!(404)
            } else {
                route
                    .answer_about_presentation(reading)
                    .unwrap_or_else(|| route.answer_for((who, person), has, situation))
            };
            // Otherwise the limits on how often someone may ask would answer.
            app.travel(1.minutes());
            // An answer of 404 is compared as a whole below.
            let others: Vec<String> = if expected == json!(404) {
                Vec::new()
            } else {
                Dataset::query()
                    .filter(Dataset::id.ne(world.people.dataset.id))
                    .get()
                    .await?
                    .iter()
                    .map(|dataset| dataset.id.to_string())
                    .collect()
            };

            if method == Method::GET {
                let head = answer(
                    &app,
                    &ask(&app, &Method::HEAD, address, &ways[0], None, world.sender(person)).await,
                );
                // Some handlers of Laravel refuse `HEAD` for everyone, which tells nobody anything.
                if head != expected && head != json!(405) {
                    wrong.push(format!("{name} as {who}: {head} for HEAD instead of {expected}"));
                }
            }
            let response = ask(&app, &method, address, &ways[0], body.as_ref(), world.sender(person)).await;
            let got = answer(&app, &response);
            if got != expected {
                wrong.push(format!("{name} as {who}: {got} instead of {expected}"));
                continue;
            }
            has_changed |= method != Method::GET && may_change && got != json!(404);

            if got == json!(404) {
                // Someone who guesses must not learn from any answer whether they are right. A wrong
                // form must not answer differently either.
                let mut bodies = vec![None];
                bodies.extend(body.as_ref().map(Some));
                for (way, headers) in ways.iter().enumerate() {
                    for body in bodies.iter().copied() {
                        app.travel(1.minutes());
                        let mut answers = Vec::new();
                        for address in &addresses {
                            let asked = (method.clone(), address.clone(), who, way, body.is_some());
                            if let Some(answer) = known.get(&asked) {
                                answers.push(answer.clone());
                                continue;
                            }
                            let response = ask(&app, &method, address, headers, body, world.sender(person)).await;
                            if response.status() != 404 {
                                wrong.push(format!("{name} as {who}: {} for {address}", response.status()));
                            }
                            let answer = without_account(comparable(&response, address));
                            known.insert(asked, answer.clone());
                            answers.push(answer);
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
                // Only the owner learns who else has access, but everyone sees their own name and address.
                let others_with_access: Vec<_> = world
                    .people
                    .everyone()
                    .into_iter()
                    // Administrators see all accounts, but not who has access to what.
                    .filter(|_| !matches!(route, Route::Administer(_)))
                    .filter(|(other, _)| (right < Right::Manage || route.guarded_project().is_some()) && *other != who)
                    .filter_map(|(other, user)| Some((other, user?)))
                    // The page of a project names its owner, and tells the owner who the members are.
                    .filter(|(other, _)| {
                        route.guarded_project().is_none()
                            || !(*other == "project owner" || to_project == Right::Manage && in_project(other))
                    })
                    // The page of a dataset names its owner, and that of a presentation its author.
                    .flat_map(|(other, user)| {
                        let is_named = other == "owner" || about_presentation && other == AUTHOR;
                        [Some(&user.email), (!is_named).then_some(&user.name)]
                    })
                    .flatten()
                    .cloned()
                    .chain((right < Right::Manage || route.guarded_project().is_some()).then(|| INVITED.to_owned()))
                    .collect();
                let decoy = [DECOY.to_owned()];
                let dataset = &world.people.dataset;
                let details = [dataset.id.to_string(), dataset.title.clone()];
                let may_name = right == Right::Find && route.names_found();
                // Authors read their own draft, also what they once wrote about a dataset that is closed to them now.
                let wrote_it = matches!(route, Route::WritePresentation(_));
                let of_draft = &world.of_draft;
                let mut hidden = others
                    .iter()
                    .chain(&decoy)
                    .chain(&others_with_access)
                    .chain(
                        world
                            .private
                            .iter()
                            .filter(|secret| right < Right::See && !(may_name && details.contains(secret)))
                            .filter(|secret| !(wrote_it && of_draft.contains(secret))),
                    )
                    .chain(
                        world
                            .of_version
                            .iter()
                            .filter(|_| is_unreleased(situation) && right < Right::Edit && who != "reviewer")
                            .filter(|secret| !(wrote_it && of_draft.contains(secret))),
                    );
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
        "\nThese answers differ from app/tests/access-matrix/:\n{}",
        wrong.join("\n")
    );

    Ok(())
}

/// The routes of the API, with a new world for each.
fn api_routes() -> impl Iterator<Item = (String, Method, String, Route)> {
    matrix()
        .into_iter()
        .filter(|(_, route)| route.scope().is_some())
        .map(|(name, route)| {
            let (method, uri) = name.split_once(' ').expect("a method and an address");
            let (method, uri) = (method.parse().expect("a method"), uri.to_owned());
            (name, method, uri, route)
        })
}

fn body_of(world: &World, route: &Route) -> Option<Value> {
    let body = world.fill(&route.send()?.to_string());
    Some(serde_json::from_str(&body).expect("JSON"))
}

/// Asks for something that exists and for things that do not. All must get the same answer.
async fn assert_refused(
    app: &Application,
    world: &World,
    (name, method, uri, route): &(String, Method, String, Route),
    secret: &str,
    status: u16,
    case: &str,
) {
    let body = body_of(world, route);
    // Outside `/api`, a request that does not ask for JSON gets a page instead.
    let headers = [("accept", "application/json".to_owned())];
    let mut answers = Vec::new();
    for address in &world.addresses(uri) {
        for body in [body.as_ref(), None] {
            app.travel(1.seconds());
            let response = ask(app, method, address, &headers, body, Sender::Token(secret)).await;
            assert_eq!(response.status(), status, "{name} {case}: {address}");
            answers.push(comparable(&response, address));
        }
    }
    assert!(
        answers.iter().all(|answer| *answer == answers[0]),
        "{name} {case}: a hidden and a missing one answer differently"
    );
}

#[laravel::test]
async fn a_bad_token_gets_401_everywhere(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let files = Files::make();
    for route in api_routes() {
        let world = World::create(&app, &files, None, route.3.version()).await?;
        let owner = &world.people.owner;
        let ended = tokens::issue(owner, "Ended", Holder::Script, true, 30).await?;
        let expired = tokens::issue(owner, "Expired", Holder::Script, true, 1).await?;
        ended.token().revoke().await?;
        app.travel(1.days());

        for (case, secret) in [
            ("an unknown token", "geotrove_unknown"),
            ("an ended token", ended.plain_text()),
            ("an expired token", expired.plain_text()),
        ] {
            assert_refused(&app, &world, &route, secret, 401, case).await;
        }
    }

    Ok(())
}

#[laravel::test]
async fn every_token_gets_what_its_scopes_and_its_kind_allow_1(app: Application) -> laravel::Result<()> {
    tokens_get_what_is_listed(app, 0).await
}

#[laravel::test]
async fn every_token_gets_what_its_scopes_and_its_kind_allow_2(app: Application) -> laravel::Result<()> {
    tokens_get_what_is_listed(app, 1).await
}

#[laravel::test]
async fn every_token_gets_what_its_scopes_and_its_kind_allow_3(app: Application) -> laravel::Result<()> {
    tokens_get_what_is_listed(app, 2).await
}

#[laravel::test]
async fn every_token_gets_what_its_scopes_and_its_kind_allow_4(app: Application) -> laravel::Result<()> {
    tokens_get_what_is_listed(app, 3).await
}

async fn tokens_get_what_is_listed(app: Application, share: usize) -> laravel::Result<()> {
    let _queue = queue::fake();
    let files = Files::make();
    let assistants = assistant_levels();
    let people = &levels()["held back"];

    for route in api_routes().skip(share).step_by(4) {
        for (holder, may_write) in [
            (Holder::Script, false),
            (Holder::Script, true),
            (Holder::Assistant, false),
            (Holder::Assistant, true),
        ] {
            let allowed = match route.3.scope().expect("a scope") {
                Scope::Read => true,
                Scope::Write => may_write,
                Scope::Share => may_write && holder == Holder::Script,
            };
            // What the owner lets assistants do makes no difference for a script.
            let situations: Vec<_> = match holder {
                Holder::Script => vec![("held back", people)],
                Holder::Assistant => assistants
                    .iter()
                    .map(|(name, rights)| (name.as_str(), rights))
                    .collect(),
            };

            for (situation, rights) in situations {
                let mut world = World::create(&app, &files, None, route.3.version()).await?;
                arrange_for_assistants(situation, &world.people).await?;
                let mut has_changed = false;
                let names: Vec<_> = world.people.everyone().iter().map(|(who, _)| *who).collect();
                // A script may do what its person may. An assistant sees what guests see, and the draft that the world
                // publishes is not open to it.
                let presentation_levels = presentation_levels();
                let published = &presentation_levels[published_in("held back")];

                for who in names {
                    let reading = match holder {
                        _ if route.3.guarded_presentation().is_none() => Reading::None,
                        Holder::Script => published[who],
                        Holder::Assistant => published["guest"],
                    };
                    // Guests have no token, so no assistant either.
                    let may_change =
                        rights.get(who).is_some_and(|right| *right >= Right::Upload) || reading >= Reading::TakeDown;
                    if has_changed && may_change {
                        world = World::create(&app, &files, None, route.3.version()).await?;
                        arrange_for_assistants(situation, &world.people).await?;
                        has_changed = false;
                    }
                    let Some(person) = world.people.find(who) else { continue };
                    let case = format!("as {who}, {holder:?}, may write: {may_write} ({situation})");
                    let token = tokens::issue(person, "Test", holder, may_write, 30).await?;
                    if person.disabled_at.is_some() {
                        assert_refused(&app, &world, &route, token.plain_text(), 401, &case).await;
                        continue;
                    }
                    if !allowed {
                        assert_refused(&app, &world, &route, token.plain_text(), 403, &case).await;
                        continue;
                    }

                    let expected = match &route.3 {
                        Route::None(Open {
                            token: Some(answer), ..
                        }) => answer.clone(),
                        Route::Edit(route) if route.upload && rights[who] >= Right::Upload => route.answer.clone(),
                        other => other
                            .answer_about_presentation(reading)
                            .unwrap_or_else(|| other.answer_for((who, Some(person)), rights[who], situation)),
                    };
                    if expected == json!(404) {
                        assert_refused(&app, &world, &route, token.plain_text(), 404, &case).await;
                        continue;
                    }
                    let (name, method, uri, _) = &route;
                    let sender = Sender::Token(token.plain_text());
                    let address = world.fill(uri);
                    let headers = [("accept", "application/json, text/event-stream".to_owned())];
                    let body = body_of(&world, &route.3);
                    let response = ask(&app, method, &address, &headers, body.as_ref(), sender).await;
                    assert_eq!(answer(&app, &response), expected, "{name} {case}");
                    has_changed |= *method != Method::GET && may_change;
                    // Authors read their own draft, also what they once wrote about a dataset that is closed to them now.
                    let wrote_it = matches!(route.3, Route::WritePresentation(_));
                    if rights[who] < Right::See {
                        let text = response.text();
                        let mut private = world
                            .private
                            .iter()
                            .filter(|secret| !(wrote_it && world.of_draft.contains(secret)));
                        assert!(!private.any(|secret| text.contains(secret.as_str())), "{name} {case}");
                    }
                }
            }
        }
    }

    Ok(())
}

/// The owner has not let assistants read the dataset. The one that created it can only finish the
/// upload, and no longer than nobody else can open the dataset.
#[laravel::test]
async fn an_assistant_finishes_the_upload_of_what_it_created(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let files = Files::make();
    for route in api_routes() {
        let Some((_, guarded)) = route.3.guarded() else {
            continue;
        };
        if route.3.scope() == Some(Scope::Share) {
            continue;
        }

        for (situation, may_upload) in [("held back, shared with nobody", true), ("held back", false)] {
            let world = World::create(&app, &files, None, route.3.version()).await?;
            arrange_for_assistants(situation, &world.people).await?;
            let creator = tokens::issue(&world.people.owner, "Creator", Holder::Assistant, true, 30).await?;
            let other = tokens::issue(&world.people.owner, "Other", Holder::Assistant, true, 30).await?;
            let mut dataset = world.people.dataset.clone();
            update!(dataset {
                created_through: Some(creator.token().id)
            })
            .await?;

            assert_refused(&app, &world, &route, other.plain_text(), 404, "another assistant").await;
            if !(guarded.upload && may_upload) {
                assert_refused(&app, &world, &route, creator.plain_text(), 404, situation).await;
                continue;
            }
            let (name, method, uri, _) = &route;
            let sender = Sender::Token(creator.plain_text());
            let body = body_of(&world, &route.3);
            let response = ask(&app, method, &world.fill(uri), &[], body.as_ref(), sender).await;
            assert_eq!(answer(&app, &response), guarded.answer, "{name}");
            assert!(!response.text().contains(&dataset.title), "{name}");
        }
    }

    Ok(())
}
