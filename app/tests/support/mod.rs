//! What several test files share. Each file uses only some of it.
#![allow(dead_code)]

pub mod asking;
pub mod assistants;
pub mod converter;
pub mod institute;
pub mod levels;
pub mod mcp;
pub mod photos;
pub mod presentation_reviewing;
pub mod presentations;
pub mod proposals;
pub mod raster;
pub mod reviewing;
pub mod table;
pub mod vector;
pub mod world;

use std::path::Path;
use std::process::Command;

use app::models::{
    AccessDecision, AccessRequest, Dataset, DatasetVersion, Grant, GrantRole, Group, GroupMember, Kind, Project,
    ProjectAccess, ProjectMember, Review, Role, Status, User,
};
use app::services::large_files::LargeFiles;
use laravel::axum::body::Body;
use laravel::axum::http::{Request, Response};
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use tower::ServiceExt;

/// A person with a confirmed email address.
pub async fn user() -> laravel::Result<User> {
    User::factory().create().await
}

pub async fn administrator() -> laravel::Result<User> {
    create!(User::factory() { is_admin: true }).await
}

/// Someone who is staff until the given dates: by signing in at the institute, and by the command.
pub async fn staff(by_sign_in: Option<Timestamp>, by_hand: Option<Timestamp>) -> laravel::Result<User> {
    create!(User::factory() {
        staff_until: by_sign_in,
        staff_by_hand_until: by_hand,
    })
    .await
}

pub async fn dataset_of(owner: &User) -> laravel::Result<Dataset> {
    create!(Dataset {
        owner_id: owner.id,
        title: "Snow depth",
        description: "Measured every winter.",
        licence: "CC BY 4.0",
    })
    .await
}

pub async fn grant(dataset: &Dataset, user: &User, expires_at: Option<Timestamp>) -> laravel::Result<Grant> {
    create!(Grant {
        dataset_id: dataset.id,
        user_id: user.id,
        expires_at: expires_at,
    })
    .await
}

/// A group with these people in it. Every name is another one.
pub async fn group_of(people: &[&User]) -> laravel::Result<Group> {
    let group = create!(Group {
        name: format!("Group {}", laravel::str::uuid7()),
    })
    .await?;
    for person in people {
        join(&group, person).await?;
    }

    Ok(group)
}

pub async fn join(group: &Group, person: &User) -> laravel::Result<GroupMember> {
    create!(GroupMember {
        group_id: group.id,
        user_id: person.id,
    })
    .await
}

/// A grant that also lets the person change the dataset.
pub async fn editor(dataset: &Dataset, user: &User, expires_at: Option<Timestamp>) -> laravel::Result<Grant> {
    create!(Grant {
        dataset_id: dataset.id,
        user_id: user.id,
        role: GrantRole::Editor,
        expires_at: expires_at,
    })
    .await
}

pub async fn grant_group(dataset: &Dataset, group: &Group, expires_at: Option<Timestamp>) -> laravel::Result<Grant> {
    create!(Grant {
        dataset_id: dataset.id,
        group_id: group.id,
        expires_at: expires_at,
    })
    .await
}

pub async fn member_group(
    project: &Project,
    group: &Group,
    role: Role,
    expires_at: Option<Timestamp>,
) -> laravel::Result<ProjectMember> {
    create!(ProjectMember {
        project_id: project.id,
        group_id: group.id,
        role: role,
        expires_at: expires_at,
    })
    .await
}

pub async fn project_of(owner: &User, access: ProjectAccess) -> laravel::Result<Project> {
    create!(Project {
        name: "Alpine water",
        owner_id: owner.id,
        access: access,
    })
    .await
}

pub async fn member(
    project: &Project,
    user: &User,
    role: Role,
    expires_at: Option<Timestamp>,
) -> laravel::Result<ProjectMember> {
    create!(ProjectMember {
        project_id: project.id,
        user_id: user.id,
        role: role,
        expires_at: expires_at,
    })
    .await
}

/// What a chat or a social network reads from the head of a page.
pub fn tag(page: &TestResponse, name: &str) -> String {
    let page = page.text();
    let (_, rest) = page
        .split_once(&format!("property=\"{name}\" content=\""))
        .unwrap_or_else(|| panic!("no {name}: {page}"));
    rest.split_once('"').expect("an end").0.to_owned()
}

/// The next version of the dataset, ready and released.
pub async fn version_of(dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let last: Option<i32> = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id))
        .max(DatasetVersion::number)
        .await?;

    create!(DatasetVersion {
        dataset_id: dataset.id,
        number: last.unwrap_or(0) + 1,
        kind: Kind::Raster,
        status: Status::Ready,
        original_key: "originals/test",
        original_name: "snow.tif",
        size_bytes: 1,
        released_at: laravel::now(),
    })
    .await
}

/// A version with the given outline: west, south, east and north.
pub async fn outlined_version(
    dataset: &Dataset,
    number: i32,
    kind: Kind,
    status: Status,
    bounds: [f64; 4],
) -> laravel::Result<()> {
    let version = create!(DatasetVersion {
        dataset_id: dataset.id,
        number: number,
        kind: kind,
        status: status,
        original_key: "originals/test",
        original_name: "data.tif",
        size_bytes: 1,
        released_at: in_days(0).filter(|_| status == Status::Ready),
    })
    .await?;
    let [west, south, east, north] = bounds;
    let id = version.id;
    laravel::db::query!("UPDATE dataset_versions SET footprint = ST_MakeEnvelope({west}, {south}, {east}, {north}, 4326) WHERE id = {id}")
        .update()
        .await?;
    Ok(())
}

pub fn in_days(days: i64) -> Option<Timestamp> {
    Some(laravel::now().plus(days.days()).into())
}

/// The title of the dataset that nobody in `People` may see.
pub const DECOY: &str = "Hidden depth";

/// Everyone who may ask for a dataset, and who of them may see and manage it.
pub struct People {
    pub dataset: Dataset,
    pub owner: User,
    pub colleague: User,
    /// Someone in a group that the dataset is shared with.
    pub grouped: User,
    pub editor: User,
    /// Those who get nothing as long as the dataset is held back.
    pub refused: Vec<(&'static str, Option<User>)>,
    /// The group that the dataset is sent to for a review. Those who own, edit or administer it are in it too.
    pub reviewers: Group,
    /// The project of some of them. The dataset is not in it yet.
    pub project: Project,
}

impl People {
    /// Everyone, with those who may change something last.
    pub fn everyone(&self) -> Vec<(&'static str, Option<&User>)> {
        self.refused
            .iter()
            .map(|(who, person)| (*who, person.as_ref()))
            .chain([
                ("colleague through a group", Some(&self.grouped)),
                ("colleague", Some(&self.colleague)),
                ("editor", Some(&self.editor)),
                ("owner", Some(&self.owner)),
            ])
            .collect()
    }

    /// Nobody for a guest, who has no account.
    pub fn find(&self, name: &str) -> Option<&User> {
        self.everyone()
            .into_iter()
            .find_map(|(who, person)| person.filter(|_| who == name))
    }

    pub fn named(&self, name: &str) -> &User {
        self.find(name).expect("one of the people")
    }
}

/// A request for access, without the page. It waits.
pub async fn ask_for(dataset: &Dataset, person: &User) -> laravel::Result<AccessRequest> {
    create!(AccessRequest {
        dataset_id: dataset.id,
        user_id: person.id,
        reason: "For my thesis",
    })
    .await
}

/// A review of the dataset, or of the release of one version, without the page. It waits.
pub async fn send_for_review(
    dataset: &Dataset,
    group: &Group,
    version: Option<&DatasetVersion>,
) -> laravel::Result<Review> {
    let wish = match version {
        Some(version) => json!({ "kind": "release", "version_id": version.id }),
        None => json!({ "kind": "open", "agreed_access": "public", "on_request": false, "versions": [] }),
    };

    create!(Review {
        dataset_id: dataset.id,
        group_id: group.id,
        version_id: version.map(|version| version.id),
        wish: wish,
        seen: json!({}),
    })
    .await
}

pub async fn people() -> laravel::Result<People> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let (colleague, expired) = (user().await?, user().await?);
    // The staff date changes nothing for an account that counts as a guest.
    let unverified = create!(User::factory().unverified() { staff_until: in_days(1) }).await?;
    grant(&dataset, &colleague, None).await?;
    grant(&dataset, &expired, in_days(-1)).await?;
    editor(&dataset, &unverified, None).await?;
    let mut disabled = user().await?;
    update!(disabled {
        disabled_at: laravel::now(),
        staff_by_hand_until: in_days(1),
    })
    .await?;
    editor(&dataset, &disabled, None).await?;

    let (editing, former_editor) = (user().await?, user().await?);
    editor(&dataset, &editing, None).await?;
    editor(&dataset, &former_editor, in_days(-1)).await?;

    // Whoever counts as a guest gets nothing through a group either. The former member is in another group now.
    let (grouped, former_grouped) = (user().await?, user().await?);
    let group = group_of(&[&grouped, &unverified, &disabled]).await?;
    join(&group, &former_grouped).await?.delete().await?;
    grant_group(&dataset, &group, None).await?;
    group_of(&[&former_grouped]).await?;

    // Someone else's dataset, shared with someone else, which must not turn up anywhere.
    let mut decoy = dataset_of(&user().await?).await?;
    update!(decoy { title: DECOY }).await?;
    grant(&decoy, &user().await?, None).await?;

    let (project_owner, viewer, contributor) = (user().await?, user().await?, user().await?);
    let (former, elsewhere) = (user().await?, user().await?);
    let project = project_of(&project_owner, ProjectAccess::Shared).await?;
    member(&project, &viewer, Role::Viewer, None).await?;
    member(&project, &contributor, Role::Contributor, in_days(1)).await?;
    member(&project, &former, Role::Contributor, in_days(-1)).await?;
    let through_group = user().await?;
    member_group(&project, &group_of(&[&through_group]).await?, Role::Viewer, None).await?;
    member(&project, &unverified, Role::Contributor, None).await?;
    member(&project, &disabled, Role::Contributor, None).await?;
    let other = project_of(&user().await?, ProjectAccess::Public).await?;
    member(&other, &elsewhere, Role::Contributor, None).await?;

    // Neither gets anything by asking.
    let (asking, turned_down) = (user().await?, user().await?);
    ask_for(&dataset, &asking).await?;
    let mut refused = ask_for(&dataset, &turned_down).await?;
    update!(refused {
        decision: Some(AccessDecision::Refused),
        decided_at: laravel::now(),
    })
    .await?;

    let (reviewer, former_reviewer, administers) = (user().await?, user().await?, administrator().await?);
    let reviewers = group_of(&[&reviewer, &owner, &editing, &administers, &unverified, &disabled]).await?;
    join(&reviewers, &former_reviewer).await?.delete().await?;

    Ok(People {
        dataset,
        reviewers,
        owner,
        colleague,
        grouped,
        editor: editing,
        project,
        refused: vec![
            ("guest", None),
            ("stranger", Some(user().await?)),
            ("someone who has asked", Some(asking)),
            ("someone whose request was refused", Some(turned_down)),
            ("unverified account", Some(unverified)),
            ("colleague with an expired grant", Some(expired)),
            ("expired editor", Some(former_editor)),
            ("former group member", Some(former_grouped)),
            ("project owner", Some(project_owner)),
            ("project member", Some(viewer)),
            ("project contributor", Some(contributor)),
            ("project member through a group", Some(through_group)),
            ("former project contributor", Some(former)),
            ("member of another project", Some(elsewhere)),
            ("disabled account with a grant", Some(disabled)),
            ("administrator", Some(administers)),
            ("another administrator", Some(administrator().await?)),
            ("staff", Some(staff(in_days(1), None).await?)),
            ("former staff", Some(staff(in_days(-1), in_days(-2)).await?)),
            ("reviewer", Some(reviewer)),
            ("former reviewer", Some(former_reviewer)),
        ],
    })
}

/// An answer without what may differ between two requests, to compare the one for a hidden record
/// with the one for a missing record. `id` is the id or the whole address that was asked for.
pub fn comparable(response: &TestResponse, id: &str) -> Vec<String> {
    // These change with every request, or with the length of the address.
    let varies = [
        "x-request-id",
        "date",
        "set-cookie",
        "content-length",
        "x-ratelimit-remaining",
    ];
    let mut headers: Vec<_> = response
        .headers()
        .iter()
        .filter(|(name, _)| !varies.contains(&name.as_str()))
        .map(|(name, value)| format!("{name}: {}", String::from_utf8_lossy(value.as_bytes())))
        .collect();
    headers.sort();

    // The page repeats the address that was asked for; nothing else may differ.
    [response.status().to_string(), response.text()]
        .into_iter()
        .chain(headers)
        // JSON inside a page may write a slash as `\/`.
        .map(|part| part.replace("\\/", "/").replace(id, "ID"))
        .collect()
}

/// Asks for a page as a signed-in person and leaves the body unread, as a slow browser would.
pub async fn open(app: &Application, person: &User, url: &str) -> Response<Body> {
    let login = app
        .post("/login")
        .form([("email", person.email.as_str()), ("password", "password")])
        .await;
    let cookies: Vec<_> = login
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|cookie| cookie.to_str().ok()?.split(';').next())
        .collect();
    let request = Request::builder()
        .uri(url)
        .header("host", "localhost")
        .header("cookie", cookies.join("; "))
        .body(Body::empty())
        .unwrap();

    app.clone().into_router().oneshot(request).await.unwrap()
}

/// A version whose original is `file`, under a path that no other test uses.
pub async fn version_with(
    app: &Application,
    dataset: &Dataset,
    name: &str,
    file: &Path,
) -> laravel::Result<DatasetVersion> {
    let mut version = version_of(dataset).await?;
    let key = format!("tests/{}", version.id);
    app.resolve::<LargeFiles>().await.store_file(&key, file).await?;
    let size = i64::try_from(std::fs::metadata(file)?.len())?;
    update!(version {
        original_key: key,
        original_name: name,
        size_bytes: size,
    })
    .await?;

    Ok(version)
}

/// Frees the space of a large original, because all test runs share one bucket.
pub async fn delete_original(version: &DatasetVersion) -> laravel::Result<()> {
    storage::disk("s3")?.delete(&version.original_key).await
}

/// Runs one of the programs that make map-ready files.
pub fn run(program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("{program} is needed for these tests: {error}"));
    assert!(
        out.status.success(),
        "{program}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The map tile that holds a point.
pub fn tile_at(z: u8, longitude: f64, latitude: f64) -> (u32, u32) {
    let size = f64::from(1u32 << z);
    let x = (longitude + 180.0) / 360.0 * size;
    let y = (1.0 - latitude.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * size;
    (x as u32, y as u32)
}

/// Puts `file` where the map-ready copy of a version belongs.
pub async fn store_derived(app: &Application, version: &DatasetVersion, file: &Path) -> laravel::Result<()> {
    app.resolve::<LargeFiles>()
        .await
        .store_file(&version.derived_key(), file)
        .await
}

/// The three ways to ask for a page: as a browser, as a script, and as a page that is already open.
pub async fn ways_to_ask(app: &Application) -> [Vec<(&'static str, String)>; 3] {
    // Without the current version, Inertia answers 409 and asks for a fresh page.
    let page = app.get("/login").await.assert_inertia().page().version.clone();
    let html = ("accept", "text/html".to_owned());

    [
        vec![html.clone()],
        vec![("accept", "application/json".to_owned())],
        vec![html, ("x-inertia", "true".to_owned()), ("x-inertia-version", page)],
    ]
}

/// Checks that everyone who may not see a version gets the same answer for it as for one that does
/// not exist, also when they know the tag of what they ask for. `addresses` lists what to ask for.
pub async fn assert_hidden(
    app: &Application,
    people: &People,
    hidden: &str,
    etag: &str,
    addresses: impl Fn(&str) -> Vec<String>,
) {
    let missing = laravel::str::uuid7().to_string();
    let kinds = ways_to_ask(app).await;
    let ids = [hidden, &missing, "not-an-id"];
    for (who, person) in &people.refused {
        for headers in &kinds {
            for index in 0..addresses(hidden).len() {
                for tag in [None, Some(etag), Some("*")] {
                    let mut answers = Vec::new();
                    for id in ids {
                        let address = addresses(id).swap_remove(index);
                        let mut request = app.get(address.clone());
                        for (name, value) in headers {
                            request = request.header(name, value);
                        }
                        if let Some(tag) = tag {
                            request = request.header("if-none-match", tag);
                        }
                        if let Some(person) = person {
                            request = request.acting_as(person);
                        }
                        let response = request.await;
                        assert_eq!(response.status(), 404, "{who} {address}");
                        answers.push(comparable(&response, id));
                    }
                    assert!(
                        answers.iter().all(|answer| *answer == answers[0]),
                        "{who} {headers:?} {}",
                        addresses(hidden)[index]
                    );
                }
            }
        }
    }
}
