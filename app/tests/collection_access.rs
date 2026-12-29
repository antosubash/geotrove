//! Who gets which photo of a collection that is open to others, as the table under “Access” in
//! `docs/plans/image-collections.md` says.

mod support;

use std::num::NonZeroU32;

use app::models::{
    AccessLog, AgreedAccess, Dataset, DatasetVersion, Image, ImageState, ProjectAccess, Proposal, Role, User,
};
use app::policies::Visitor;
use app::services::collections::RESERVED;
use app::services::tokens::Holder;
use app::settings;
use laravel::feature;
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use support::assistants::token;
use support::levels::{open, open_as_administrator, open_from};
use support::mcp::call;
use support::photos::{PLACE, archive_of, cover, photo};
use support::{People, in_days, member, people, ways_to_ask};

/// One photo in each state, and what each kind of visitor gets.
struct Photos {
    version: DatasetVersion,
    /// Checked, with a licence that lets everyone use it.
    open: Image,
    /// Checked, but not for everyone.
    reserved: Image,
    unchecked: Image,
    withheld: Image,
    waiting: Image,
    failed: Image,
}

impl Photos {
    async fn of(people: &People) -> laravel::Result<Self> {
        let version = archive_of(&people.dataset).await?;
        let covered = async |name: &str| cover(photo(&version, name, Some(PLACE)).await?, &json!([])).await;
        let mut open = covered("open-secret.jpg").await?;
        check(&mut open).await?;
        let mut reserved = covered("reserved-secret.jpg").await?;
        check(&mut reserved).await?;
        update!(reserved { licence: RESERVED }).await?;
        let mut withheld = covered("withheld-secret.jpg").await?;
        check(&mut withheld).await?;
        update!(withheld {
            withheld_at: laravel::now()
        })
        .await?;
        let unchecked = covered("unchecked-secret.jpg").await?;
        let waiting = photo(&version, "waiting-secret.jpg", Some(PLACE)).await?;
        let mut failed = photo(&version, "failed-secret.jpg", Some(PLACE)).await?;
        update!(failed {
            state: ImageState::Failed,
            failure_reason: "secret"
        })
        .await?;

        Ok(Self {
            version,
            open,
            reserved,
            unchecked,
            withheld,
            waiting,
            failed,
        })
    }

    fn all(&self) -> [(&'static str, &Image); 6] {
        [
            ("open", &self.open),
            ("reserved", &self.reserved),
            ("unchecked", &self.unchecked),
            ("withheld", &self.withheld),
            ("waiting", &self.waiting),
            ("failed", &self.failed),
        ]
    }
}

async fn check(image: &mut Image) -> laravel::Result<()> {
    update!(image {
        state: ImageState::Checked
    })
    .await
}

fn by(request: TestRequest, person: Option<&User>) -> TestRequest {
    match person {
        Some(person) => request.acting_as(person),
        None => request,
    }
}

/// The photos that this person gets, in the order of `Photos::all`.
async fn gets(app: &Application, photos: &Photos, person: Option<&User>) -> Vec<&'static str> {
    let mut got = Vec::new();
    for (name, image) in photos.all() {
        let mut answers = Vec::new();
        for size in ["small", "medium", "full"] {
            let address = format!("/images/{}/{size}", image.id);
            answers.push(by(app.get(&address), person).await.status().as_u16());
            let tag = format!("\"{}-{size}.jpg\"", image.current_run_id.unwrap());
            let again = by(app.get(&address), person).header("if-none-match", tag).await;
            answers.push(if again.status() == 304 {
                200
            } else {
                again.status().as_u16()
            });
        }
        answers.dedup();
        assert_eq!(answers.len(), 1, "{name}");
        match answers[0] {
            200 => got.push(name),
            other => assert_eq!(other, 404, "{name}"),
        }
    }

    got
}

/// The ids on the map of this person, or nothing if they do not find the collection.
async fn on_map(app: &Application, dataset: &Dataset, person: Option<&User>) -> Option<Vec<Value>> {
    let map = by(app.get(format!("/datasets/{}/images.geojson", dataset.id)), person).await;
    if map.status() == 404 {
        return None;
    }
    let features = map.assert_ok().json()["features"].clone();
    Some(
        features
            .as_array()
            .unwrap()
            .iter()
            .map(|feature| feature["properties"].clone())
            .collect(),
    )
}

async fn page(app: &Application, dataset: &Dataset, person: Option<&User>) -> TestResponse {
    let [.., headers] = ways_to_ask(app).await;
    let request = by(app.get(format!("/datasets/{}", dataset.id)), person);
    headers
        .into_iter()
        .fold(request, |request, (name, value)| request.header(name, value))
        .await
}

const NOTHING: [&str; 0] = [];
const COVERED: [&str; 4] = ["open", "reserved", "unchecked", "withheld"];
const BY_NAME: [&str; 2] = ["open", "reserved"];
const EVERYONE: [&str; 1] = ["open"];

#[laravel::test]
async fn each_person_gets_what_the_table_of_the_plan_says(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    let members = [
        "project owner",
        "project member",
        "project contributor",
        "project member through a group",
    ];

    for (agreed, access, to_members, to_staff, to_everyone) in [
        (None, None, false, false, false),
        (None, Some(ProjectAccess::Public), false, false, false),
        (
            Some(AgreedAccess::Public),
            Some(ProjectAccess::Private),
            false,
            false,
            false,
        ),
        (
            Some(AgreedAccess::Shared),
            Some(ProjectAccess::Shared),
            true,
            false,
            false,
        ),
        (
            Some(AgreedAccess::Public),
            Some(ProjectAccess::Shared),
            true,
            false,
            false,
        ),
        (
            Some(AgreedAccess::Internal),
            Some(ProjectAccess::Public),
            true,
            true,
            false,
        ),
        (Some(AgreedAccess::Internal), None, false, true, false),
        (
            Some(AgreedAccess::Public),
            Some(ProjectAccess::Public),
            true,
            true,
            true,
        ),
        (Some(AgreedAccess::Public), None, false, true, true),
    ] {
        open(&people, agreed, access).await?;
        for (who, person) in people.everyone() {
            let case = format!("{agreed:?} in {access:?}, {who}");
            let expected: &[&str] = match who {
                "owner" => &["open", "reserved", "unchecked", "withheld", "waiting", "failed"],
                "editor" => &COVERED,
                "colleague" | "colleague through a group" => &BY_NAME,
                who if to_members && members.contains(&who) => &BY_NAME,
                "staff" if to_staff => &BY_NAME,
                _ if to_everyone => &EVERYONE,
                _ => &NOTHING,
            };
            assert_eq!(gets(&app, &photos, person).await, expected, "{case}");

            // Nobody but the owner gets an original, or learns the name of a file.
            for (_, image) in photos.all() {
                let original = by(app.get(format!("/images/{}/original", image.id)), person).await;
                assert_eq!(original.status(), if who == "owner" { 200 } else { 404 }, "{case}");
            }
            let shown = page(&app, &people.dataset, person).await;
            let map = on_map(&app, &people.dataset, person).await;
            if expected.is_empty() {
                assert_eq!((shown.status().as_u16(), map), (404, None), "{case}");
                continue;
            }
            let map = map.expect("a map");
            // A failed photo is not on the map.
            let dots = expected.iter().filter(|name| **name != "failed").count();
            assert_eq!(map.len(), dots, "{case}");
            assert_eq!(shown.json()["props"]["photos"]["placed"], dots, "{case}");
            if who != "owner" {
                assert!(
                    map.iter()
                        .all(|photo| photo["name"].is_null() && photo["original"] == false)
                );
                assert!(!shown.text().contains("secret"), "{case}");
            }
        }
    }
    Ok(())
}

/// Counts would tell that there are photos that this person may not see.
#[laravel::test]
async fn counts_leave_out_what_a_visitor_does_not_get(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    Photos::of(&people).await?;
    let numbers = async |person: &User| {
        let props = page(&app, &people.dataset, Some(person)).await.json()["props"].clone();
        ["waiting", "covered", "to_check", "unsure"].map(|name| props["photos"][name].as_u64().unwrap())
    };
    assert_eq!(numbers(&people.owner).await, [1, 4, 1, 0]);
    // An editor learns how many are still to come, and nothing else about them.
    assert_eq!(numbers(&people.editor).await, [1, 4, 1, 0]);
    assert_eq!(numbers(&people.colleague).await, [0, 2, 0, 0]);

    let props = page(&app, &people.dataset, Some(&people.colleague)).await.json()["props"].clone();
    assert_eq!(props["photos"]["failed"]["count"], 0);
    for name in ["keep_originals", "seen_by", "agreed_access"] {
        assert!(props[name].is_null(), "{name}");
    }
    for name in ["latest", "storage"] {
        assert!(props["uploads"][name].is_null(), "{name}");
    }
    for name in ["grants", "groups", "invitations"] {
        assert_eq!(props[name], json!([]), "{name}");
    }
    assert_eq!(props["uploads"]["unfinished"], json!([]));
    Ok(())
}

#[laravel::test]
async fn withholding_covering_again_and_withdrawing_count_from_the_next_request(
    app: Application,
) -> laravel::Result<()> {
    let _queue = queue::fake();
    let people = people().await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let mut photos = Photos::of(&people).await?;
    let decide = async |action: &str, body: Value| {
        app.post(format!("/images/{}/{action}", photos.open.id))
            .acting_as(&people.editor)
            .json(body)
            .await
            .assert_no_content();
    };
    assert_eq!(gets(&app, &photos, None).await, EVERYONE);

    decide("withhold", json!({})).await;
    assert_eq!(gets(&app, &photos, None).await, NOTHING);
    assert_eq!(on_map(&app, &people.dataset, None).await, Some(Vec::new()));
    app.delete(format!("/images/{}/withhold", photos.open.id))
        .acting_as(&people.editor)
        .await
        .assert_no_content();
    assert_eq!(gets(&app, &photos, None).await, EVERYONE);

    let run = photos.open.current_run_id;
    decide("areas", json!({"run": run, "areas": [[0.1, 0.1, 0.2, 0.2]]})).await;
    assert_eq!(gets(&app, &photos, None).await, NOTHING);
    assert_eq!(gets(&app, &photos, Some(&people.colleague)).await, ["reserved"]);
    assert_eq!(on_map(&app, &people.dataset, None).await, Some(Vec::new()));
    // Also if covering it fails.
    let mut again = Image::find_or_fail(photos.open.id).await?;
    update!(again {
        state: ImageState::Failed
    })
    .await?;
    assert_eq!(gets(&app, &photos, None).await, NOTHING);

    check(&mut again).await?;
    assert_eq!(gets(&app, &photos, None).await, EVERYONE);
    update!(photos.version {
        withdrawn_at: laravel::now()
    })
    .await?;
    assert_eq!(gets(&app, &photos, None).await, NOTHING);
    assert_eq!(gets(&app, &photos, Some(&people.colleague)).await, NOTHING);
    assert_eq!(gets(&app, &photos, Some(&people.editor)).await, COVERED);
    Ok(())
}

#[laravel::test]
async fn an_editor_checks_and_withholds_but_does_not_delete(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    let editor = &people.editor;
    let ask = async |method: &str, path: &str, image: &Image| {
        app.request(method.parse().unwrap(), format!("/images/{}{path}", image.id))
            .acting_as(editor)
            .json(json!({"run": image.current_run_id, "areas": [[0.1, 0.1, 0.2, 0.2]], "longitude": 1, "latitude": 2}))
            .await
            .status()
            .as_u16()
    };
    for (method, path, answer) in [
        ("POST", "/check", 204),
        ("PATCH", "", 302),
        ("POST", "/withhold", 204),
        ("DELETE", "/withhold", 204),
        ("DELETE", "", 404),
        ("GET", "/original", 404),
        ("POST", "/areas", 204),
    ] {
        assert_eq!(ask(method, path, &photos.unchecked).await, answer, "{method} {path}");
        // Those that nothing has covered yet are not for an editor.
        for hidden in [&photos.waiting, &photos.failed] {
            assert_eq!(ask(method, path, hidden).await, 404, "{method} {path}");
        }
    }
    let run = photos.unchecked.current_run_id.unwrap();
    let checked_by = laravel::db::table("image_runs").filter(laravel::db::raw!("id = {run}"));
    assert_eq!(
        checked_by.value::<i64>("checked_by").await?,
        Some(i64::try_from(editor.id)?)
    );

    let list = app
        .get(format!("/datasets/{}/check?show=checked", people.dataset.id))
        .acting_as(editor)
        .await;
    list.assert_ok().assert_dont_see("secret");
    app.patch(format!("/datasets/{}/originals", people.dataset.id))
        .acting_as(editor)
        .json(json!({"keep": true}))
        .await
        .assert_not_found();
    // Someone who only sees the collection decides nothing.
    for path in ["check", "areas", "withhold"] {
        app.post(format!("/images/{}/{path}", photos.open.id))
            .acting_as(&people.colleague)
            .json(json!({"run": photos.open.current_run_id, "areas": [[0.1, 0.1, 0.2, 0.2]]}))
            .await
            .assert_not_found();
    }
    app.get(format!("/datasets/{}/check", people.dataset.id))
        .acting_as(&people.colleague)
        .await
        .assert_not_found();
    Ok(())
}

/// Another licence could open every photo of a public collection.
#[laravel::test]
async fn only_the_owner_changes_the_licence(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    let save = async |person: &User, licence: &str| {
        app.patch(format!("/datasets/{}", people.dataset.id))
            .acting_as(person)
            .json(json!({"title": "Walk", "licence": licence}))
            .await
    };
    save(&people.editor, "CC0-1.0").await.assert_invalid(&["licence"]);
    save(&people.editor, "CC-BY-4.0").await.assert_redirect();
    save(&people.owner, RESERVED).await.assert_redirect();
    assert_eq!(
        Image::find_or_fail(photos.open.id).await?.licence.as_deref(),
        Some(RESERVED)
    );
    open(&people, Some(AgreedAccess::Public), None).await?;
    assert_eq!(gets(&app, &photos, None).await, NOTHING);
    Ok(())
}

/// Assistants get no photos, and an administrator cannot open a collection.
#[laravel::test]
async fn assistants_and_administrators_get_no_photos(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    open_as_administrator(&people, 1).await?;
    let administrator = people.named("administrator");
    assert_eq!(gets(&app, &photos, Some(administrator)).await, NOTHING);

    open(&people, Some(AgreedAccess::Public), None).await?;
    let mut dataset = Dataset::find_or_fail(people.dataset.id).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    for person in [&people.owner, &people.editor, &people.colleague] {
        let assistant = Visitor::with_token(person.clone(), token(person, Holder::Assistant).await?.token());
        let found = Image::query().filter(Image::visible_to(&assistant)).count().await?;
        assert_eq!(found, 0);
    }
    Ok(())
}

#[laravel::test]
async fn an_opening_is_written_once_whatever_was_opened_first(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    let openings = async || {
        AccessLog::query()
            .filter(AccessLog::dataset_id.eq(people.dataset.id))
            .get()
            .await
    };
    page(&app, &people.dataset, Some(&people.owner)).await.assert_ok();
    gets(&app, &photos, Some(&people.owner)).await;
    assert_eq!(openings().await?.len(), 0);

    gets(&app, &photos, Some(&people.colleague)).await;
    page(&app, &people.dataset, Some(&people.colleague)).await.assert_ok();
    on_map(&app, &people.dataset, Some(&people.colleague)).await;
    let lines = openings().await?;
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (lines[0].user_id, lines[0].version_id),
        (Some(people.colleague.id), None)
    );
    Ok(())
}

#[laravel::test]
async fn a_collection_is_shared_by_name(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    let stranger = people.named("stranger");
    assert_eq!(gets(&app, &photos, Some(stranger)).await, NOTHING);
    app.post(format!("/datasets/{}/grants", people.dataset.id))
        .acting_as(&people.owner)
        .json(json!({"email": stranger.email}))
        .await
        .assert_valid(&[])
        .assert_session_has("status", format!("{} can now see this collection.", stranger.name));
    assert_eq!(gets(&app, &photos, Some(stranger)).await, BY_NAME);
    app.get("/datasets")
        .acting_as(stranger)
        .await
        .assert_see(&people.dataset.title);
    Ok(())
}

#[laravel::test]
async fn before_opening_a_collection_its_owner_sees_how_many_photos_that_opens(
    app: Application,
) -> laravel::Result<()> {
    let people = people().await?;
    member(&people.project, &people.owner, Role::Contributor, None).await?;
    let mut photos = Photos::of(&people).await?;
    let address = format!("/datasets/{}/project", people.dataset.id);
    let opening = async || {
        let answer = app.get(&address).acting_as(&people.owner).await;
        answer.assert_ok().assert_inertia().prop("opening").cloned().unwrap()
    };
    let set = async |wish: Value| app.patch(&address).acting_as(&people.owner).json(wish).await;
    let public = json!({"project": null, "agreed_access": "public"});
    let confirmed = json!({"project": null, "agreed_access": "public", "confirmed": true});
    let staff = json!({"project": null, "agreed_access": "internal", "confirmed": true});

    let shown = opening().await;
    assert_eq!(
        shown["photos"],
        json!({"named": 2, "everyone": 1, "unchecked": 2, "unchecked_for_everyone": 2})
    );
    assert_eq!((&shown["blocked"], &shown["versions"]), (&Value::Null, &json!([])));
    set(public).await.assert_invalid(&["confirmed"]);
    set(confirmed.clone()).await.assert_valid(&[]);
    assert_eq!(gets(&app, &photos, None).await, EVERYONE);
    set(json!({"project": null})).await.assert_valid(&[]);
    assert_eq!(gets(&app, &photos, None).await, NOTHING);

    // Nothing would open to everyone, but still to staff.
    update!(photos.open { licence: RESERVED }).await?;
    set(confirmed.clone()).await.assert_invalid(&["agreed_access"]);
    let dated = json!({"project": null, "public_from": in_days(2), "confirmed": true});
    set(dated).await.assert_invalid(&["public_from"]);
    set(staff.clone()).await.assert_valid(&[]);
    assert_eq!(gets(&app, &photos, Some(people.named("staff"))).await, BY_NAME);

    set(json!({"project": null})).await.assert_valid(&[]);
    for image in [&mut photos.open, &mut photos.reserved] {
        update!(image {
            state: ImageState::Cleaned
        })
        .await?;
    }
    assert!(opening().await["blocked"].is_string());
    set(staff).await.assert_invalid(&["agreed_access"]);

    // Members need no list, and get each photo once it is checked.
    set(json!({"project": people.project.id, "agreed_access": "shared"}))
        .await
        .assert_valid(&[]);
    let member = people.named("project member");
    assert_eq!(gets(&app, &photos, Some(member)).await, NOTHING);
    assert_eq!(page(&app, &people.dataset, Some(member)).await.status(), 200);
    Ok(())
}

#[laravel::test]
async fn a_date_opens_a_collection_by_itself(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    open_from(&people, in_days(1), None).await?;
    assert_eq!(gets(&app, &photos, None).await, NOTHING);
    open_from(&people, in_days(-1), None).await?;
    assert_eq!(gets(&app, &photos, None).await, EVERYONE);
    Ok(())
}

/// The name of an archive and how many files were in it are not for others.
#[laravel::test]
async fn programs_learn_nothing_of_the_archive(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    Photos::of(&people).await?;
    let ask = async |person: &User| -> laravel::Result<Value> {
        let secret = token(person, Holder::Script).await?;
        let answer = app
            .get(format!("/api/datasets/{}", people.dataset.id))
            .token(secret.plain_text())
            .await;
        Ok(answer.assert_ok().json())
    };
    assert_eq!(ask(&people.owner).await?["version"]["kind"], "images");
    assert_eq!(ask(&people.colleague).await?["version"], Value::Null);
    Ok(())
}

#[laravel::test]
async fn guests_have_a_limit_for_photos_too(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let photos = Photos::of(&people).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    feature::activate_with(settings::guest_tiles, NonZeroU32::new(2).expect("two")).await?;
    let ask = async |address: String| app.get(address).await.status().as_u16();
    let photo = format!("/images/{}/small", photos.open.id);
    let map = format!("/datasets/{}/images.geojson", people.dataset.id);
    assert_eq!(
        [ask(photo.clone()).await, ask(map).await, ask(photo).await],
        [200, 200, 429]
    );
    assert_eq!(gets(&app, &photos, Some(&people.colleague)).await, BY_NAME);
    Ok(())
}

/// The page on which the owner confirms a change does not say which photos it opens.
#[laravel::test]
async fn an_assistant_cannot_propose_what_opens_photos(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    Photos::of(&people).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    let token = token(&people.owner, Holder::Assistant).await?;
    let id = people.dataset.id;
    let ask = async |tool: &str, mut arguments: Value| {
        arguments["dataset_id"] = json!(id);
        call(&app, token.plain_text(), tool, arguments).await
    };
    let licence = Dataset::find_or_fail(id).await?.licence;
    for (tool, arguments) in [
        ("edit_dataset", json!({"licence": RESERVED, "title": "Another title"})),
        ("share_dataset", json!({"email": people.colleague.email})),
    ] {
        let answer = ask(tool, arguments).await;
        assert_eq!(answer["isError"], true, "{answer}");
        assert!(
            answer.to_string().contains("Only its owner can open a collection"),
            "{answer}"
        );
    }
    assert_eq!(Dataset::find_or_fail(id).await?.licence, licence);
    assert_eq!(Proposal::query().count().await?, 0);

    // Everything else can be proposed, also when the licence is sent along unchanged.
    let made = ask("edit_dataset", json!({"licence": licence, "title": "Another title"})).await;
    assert_eq!(made["structuredContent"]["state"], "waiting", "{made}");

    // Meanwhile the owner chooses another licence, and the proposal would bring the old one back.
    let mut dataset = Dataset::find_or_fail(id).await?;
    update!(dataset { licence: RESERVED }).await?;
    let proposal = Proposal::query().first_or_fail().await?;
    let url = format!("/proposals/{}", proposal.id);
    let shown = app.get(&url).acting_as(&people.owner).await;
    let props = json!(shown.assert_ok().assert_inertia().page().props);
    assert!(props["proposal"]["blocked"].is_string(), "{props}");
    app.post(format!("{url}/confirm"))
        .acting_as(&people.owner)
        .json(json!({"seen": props["seen"]}))
        .await;
    assert_eq!(Dataset::find_or_fail(id).await?.licence, RESERVED);
    Ok(())
}
