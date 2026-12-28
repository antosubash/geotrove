//! The administration screens, the role behind them, and disabled accounts.

mod support;

use app::models::{Attachment, Dataset, DatasetVersion, Status, User, ZenodoImport};
use app::policies::{AdminPolicy, Visitor};
use app::services::tokens::Holder;
use app::settings;
use laravel::auth::{Authorizable, ResetPasswordEmail};
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{feature, mail};
use support::assistants::token;
use support::{administrator, comparable, dataset_of, in_days, people, staff, user, version_of, ways_to_ask};

const PAGES: [&str; 5] = [
    "/admin",
    "/admin/accounts",
    "/admin/storage",
    "/admin/conversions",
    "/admin/settings",
];

/// Signs in with the form, as a browser does. `acting_as` would skip the checks of the session.
async fn sign_in(app: &Application, person: &User, remember: bool) -> TestResponse {
    app.post("/login")
        .form([
            ("email", person.email.as_str()),
            ("password", "password"),
            ("remember", if remember { "true" } else { "false" }),
        ])
        .await
}

async fn reaches_datasets(app: &Application, browser: &TestResponse) -> bool {
    app.get("/datasets").with_cookies_from(browser).await.status() == 200
}

async fn disable(app: &Application, admin: &User, person: &User) -> TestResponse {
    app.post(format!("/admin/accounts/{}/disabled", person.id))
        .acting_as(admin)
        .await
}

async fn enable(app: &Application, admin: &User, person: &User) -> TestResponse {
    app.delete(format!("/admin/accounts/{}/disabled", person.id))
        .acting_as(admin)
        .await
}

#[laravel::test]
async fn everyone_else_gets_the_answer_for_a_missing_page(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let mut disabled = administrator().await?;
    update!(disabled {
        disabled_at: laravel::now()
    })
    .await?;
    let mut unverified = administrator().await?;
    update!(unverified {
        email_verified_at: None::<laravel::time::Timestamp>
    })
    .await?;
    let others = [None, Some(user().await?), Some(disabled), Some(unverified)];

    for page in PAGES {
        app.get(page).acting_as(&admin).await.assert_ok();
        for headers in ways_to_ask(&app).await {
            for person in &others {
                let mut answers = Vec::new();
                for address in [page, "/no-such-page"] {
                    let mut request = app.get(address);
                    for (name, value) in &headers {
                        request = request.header(name, value);
                    }
                    if let Some(person) = person {
                        request = request.acting_as(person);
                    }
                    let response = request.await;
                    assert_eq!(response.status(), 404, "{address}");
                    answers.push(comparable(&response, address));
                }
                assert_eq!(answers[0], answers[1], "{page} {headers:?}");
            }
        }
    }

    Ok(())
}

#[laravel::test]
async fn the_command_makes_and_removes_administrators(app: Application) -> laravel::Result<()> {
    let person = user().await?;
    let is_admin = async || User::find_or_fail(person.id).await.map(|person| person.is_admin);

    app.command(&format!("accounts:admin {}", person.email.to_uppercase()))
        .await
        .assert_successful();
    assert!(is_admin().await?);
    app.get("/admin")
        .acting_as(&User::find_or_fail(person.id).await?)
        .await
        .assert_ok();

    app.command(&format!("accounts:admin {} --remove", person.email))
        .await
        .assert_successful();
    assert!(!is_admin().await?);

    app.command("accounts:admin nobody@example.org").await.assert_failed();

    Ok(())
}

#[laravel::test]
async fn only_a_working_account_becomes_administrator_or_staff(app: Application) -> laravel::Result<()> {
    let unverified = User::factory().unverified().create().await?;
    let mut disabled = user().await?;
    update!(disabled {
        disabled_at: laravel::now()
    })
    .await?;

    for person in [unverified, disabled] {
        app.command(&format!("accounts:admin {}", person.email))
            .await
            .assert_failed();
        app.command(&format!("accounts:staff {} --days 10", person.email))
            .await
            .assert_failed();
        let person = User::find_or_fail(person.id).await?;
        assert!(!person.is_admin);
        assert!(person.staff_by_hand_until.is_none());
    }

    Ok(())
}

#[laravel::test]
async fn the_command_makes_someone_staff_for_some_days(app: Application) -> laravel::Result<()> {
    // What signing in at the institute has set stays as it is.
    let person = staff(in_days(-1), None).await?;
    let is_staff = async || {
        let person = User::find_or_fail(person.id).await?;
        assert!(person.staff_until.is_some());
        Ok::<_, laravel::Error>(Visitor::in_browser(Some(person)).is_staff())
    };
    assert!(!is_staff().await?);

    app.command(&format!("accounts:staff {} --days 10", person.email.to_uppercase()))
        .await
        .assert_successful();
    assert!(is_staff().await?);
    app.travel(9.days());
    assert!(is_staff().await?);
    app.travel(1.days());
    assert!(!is_staff().await?, "the days are over");

    app.command(&format!("accounts:staff {} --days 10", person.email))
        .await
        .assert_successful();
    app.command(&format!("accounts:staff {} --days 0", person.email))
        .await
        .assert_successful();
    assert!(!is_staff().await?, "0 days end it");

    for wrong in ["-1", "367", "many"] {
        app.command(&format!("accounts:staff {} --days={wrong}", person.email))
            .await
            .assert_failed();
    }
    app.command("accounts:staff nobody@example.org --days 10")
        .await
        .assert_failed();

    Ok(())
}

#[laravel::test]
async fn no_form_makes_an_administrator(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    let _mail = mail::fake();
    app.post("/register")
        .form([
            ("name", "Ada Lovelace"),
            ("email", "ada@example.org"),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
            ("is_admin", "true"),
        ])
        .await;

    let person = User::query()
        .filter(User::email.eq("ada@example.org"))
        .first_or_fail()
        .await?;
    assert!(!person.is_admin);

    Ok(())
}

#[laravel::test]
async fn disabling_ends_sessions_and_remembered_browsers_at_once(app: Application) -> laravel::Result<()> {
    let (admin, person) = (administrator().await?, user().await?);
    let session = sign_in(&app, &person, false).await;
    let remembered = sign_in(&app, &person, true).await;
    assert!(reaches_datasets(&app, &session).await);
    assert!(reaches_datasets(&app, &remembered).await);

    disable(&app, &admin, &person).await.assert_redirect();

    assert!(!reaches_datasets(&app, &session).await);
    assert!(!reaches_datasets(&app, &remembered).await);
    // The session is over, so only the remembered sign-in is left to try.
    app.travel(1.days());
    assert!(!reaches_datasets(&app, &remembered).await);

    Ok(())
}

#[laravel::test]
async fn a_disabled_account_cannot_sign_in_or_reset_its_password(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, person) = (administrator().await?, user().await?);
    disable(&app, &admin, &person).await.assert_redirect();

    sign_in(&app, &person, true)
        .await
        .assert_invalid(&["email"])
        .assert_guest();
    app.post("/forgot-password")
        .form([("email", person.email.as_str())])
        .await
        .assert_redirect();
    mail.assert_queued_times::<ResetPasswordEmail>(0);

    Ok(())
}

fn app_with_stored_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

#[laravel::test(app = app_with_stored_sessions)]
async fn an_enabled_account_signs_in_again_but_old_sessions_stay_ended(app: Application) -> laravel::Result<()> {
    let (admin, person, other) = (administrator().await?, user().await?, user().await?);
    let session = sign_in(&app, &person, false).await;
    let remembered = sign_in(&app, &person, true).await;
    let of_other = sign_in(&app, &other, true).await;

    // Nobody used the sessions in between, so nothing else has ended them.
    disable(&app, &admin, &person).await.assert_redirect();
    enable(&app, &admin, &person).await.assert_redirect();

    assert!(!reaches_datasets(&app, &session).await);
    assert!(!reaches_datasets(&app, &remembered).await);
    assert!(reaches_datasets(&app, &of_other).await);
    let again = sign_in(&app, &User::find_or_fail(person.id).await?, false).await;
    assert!(reaches_datasets(&app, &again).await);

    Ok(())
}

#[laravel::test]
async fn people_keep_what_a_disabled_owner_shared(app: Application) -> laravel::Result<()> {
    let (admin, people) = (administrator().await?, people().await?);
    let address = format!("/datasets/{}", people.dataset.id);

    disable(&app, &admin, &people.owner).await.assert_redirect();

    app.get(&address).acting_as(&people.colleague).await.assert_ok();
    let owner = User::find_or_fail(people.owner.id).await?;
    app.get(&address).acting_as(&owner).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_long_answer_ends_when_the_account_is_disabled(_app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_of(&people.dataset).await?;
    let script = token(&people.colleague, Holder::Script).await?;
    let visitors = [
        Visitor::in_browser(Some(people.colleague.clone())),
        Visitor::with_token(people.colleague.clone(), script.token()),
    ];
    for visitor in &visitors {
        assert!(DatasetVersion::still_served(visitor, version.id).await.is_ok());
    }

    app::services::accounts::disable(&people.colleague).await?;

    for visitor in &visitors {
        assert!(DatasetVersion::still_served(visitor, version.id).await.is_err());
    }

    Ok(())
}

#[laravel::test]
async fn disabling_stops_access_tokens_for_good(app: Application) -> laravel::Result<()> {
    let (admin, people) = (administrator().await?, people().await?);
    let address = format!("/api/datasets/{}", people.dataset.id);
    let (colleague, owner) = (
        token(&people.colleague, Holder::Script).await?,
        token(&people.owner, Holder::Script).await?,
    );
    let status = async |secret: &str| app.get(&address).token(secret).await.status().as_u16();
    assert_eq!(status(colleague.plain_text()).await, 200);

    disable(&app, &admin, &people.colleague).await.assert_redirect();
    assert_eq!(status(colleague.plain_text()).await, 401);

    enable(&app, &admin, &people.colleague).await.assert_redirect();
    assert_eq!(status(colleague.plain_text()).await, 401);
    assert_eq!(status(owner.plain_text()).await, 200);

    Ok(())
}

#[laravel::test]
async fn no_token_opens_the_screens(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    for holder in [Holder::Script, Holder::Assistant] {
        let token = token(&admin, holder).await?;
        for page in PAGES {
            app.get(page).token(token.plain_text()).await.assert_not_found();
        }
        let visitor = Visitor::with_token(admin.clone(), token.token());
        assert!(!visitor.can(AdminPolicy::administer, ()).await?);
    }

    Ok(())
}

#[laravel::test]
async fn administrators_cannot_disable_themselves(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;

    assert_eq!(disable(&app, &admin, &admin).await.status(), 409);

    assert!(User::find_or_fail(admin.id).await?.disabled_at.is_none());

    Ok(())
}

#[laravel::test]
async fn disabling_twice_keeps_the_first_date(app: Application) -> laravel::Result<()> {
    let (admin, person) = (administrator().await?, user().await?);
    disable(&app, &admin, &person).await.assert_redirect();
    let first = User::find_or_fail(person.id).await?.disabled_at;
    app.travel(1.days());
    disable(&app, &admin, &person).await.assert_redirect();

    assert!(first.is_some());
    assert_eq!(User::find_or_fail(person.id).await?.disabled_at, first);

    Ok(())
}

#[laravel::test]
async fn signing_in_is_remembered_for_the_list(app: Application) -> laravel::Result<()> {
    let (admin, person) = (administrator().await?, user().await?);
    sign_in(&app, &person, false).await;
    assert!(User::find_or_fail(person.id).await?.last_login_at.is_some());

    app.get(format!("/admin/accounts?search={}", person.email.to_uppercase()))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("users.total", 1)
        .equals("users.data.0.email", person.email.as_str())
        .equals("users.data.0.is_self", false)
        .has("users.data.0.last_login_at");

    Ok(())
}

#[laravel::test]
async fn a_search_takes_any_text(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    for (search, found) in [("%25", 0), ("%00", 1), ("_", 0), ("%20%20", 1)] {
        app.get(format!("/admin/accounts?search={search}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("users.total", found);
    }

    Ok(())
}

#[laravel::test]
async fn the_list_shows_the_later_staff_date_while_it_lies_ahead(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let mut person = user().await?;
    for (by_sign_in, by_hand, shown) in [(1, 5, true), (5, 1, true), (-5, -1, false)] {
        update!(person {
            staff_until: in_days(by_sign_in),
            staff_by_hand_until: in_days(by_hand)
        })
        .await?;
        let person = User::find_or_fail(person.id).await?;
        let expected = person.staff_until.max(person.staff_by_hand_until).filter(|_| shown);
        app.get(format!("/admin/accounts?search={}", person.email))
            .acting_as(&admin)
            .await
            .assert_inertia()
            .equals("users.data.0.staff_until", json!(expected));
    }

    Ok(())
}

/// A version whose files have these sizes.
async fn stored(dataset: &Dataset, number: i32, status: Status, sizes: (i64, Option<i64>)) -> laravel::Result<()> {
    let mut version = version_of(dataset).await?;
    update!(version {
        number: number,
        status: status,
        size_bytes: sizes.0,
        derived_bytes: sizes.1,
        failure_reason: (status == Status::Failed).then(|| "This file has no coordinate system".to_owned()),
    })
    .await
}

async fn numbered(dataset: &Dataset, number: i32) -> laravel::Result<DatasetVersion> {
    DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::number.eq(number))
        .first_or_fail()
        .await
}

async fn attached(version: &DatasetVersion, size: i64) -> laravel::Result<Attachment> {
    let id = laravel::str::uuid7();
    create!(Attachment {
        id: id,
        version_id: version.id,
        name: "methods.pdf",
        size_bytes: size,
        checksum: "0".repeat(32),
        key: format!("attachments/{}/{id}/file", version.id),
    })
    .await
}

/// Zenodo's record for a version whose import has not succeeded.
async fn imported(version: &DatasetVersion) -> laravel::Result<ZenodoImport> {
    create!(ZenodoImport {
        version_id: version.id,
        record_id: 1,
        checksum: "0".repeat(32),
    })
    .await
}

#[laravel::test]
async fn storage_adds_up_for_each_account_and_in_total(app: Application) -> laravel::Result<()> {
    let (admin, small, large) = (administrator().await?, user().await?, user().await?);
    let dataset = dataset_of(&small).await?;
    stored(&dataset, 2, Status::Ready, (1_000, Some(500))).await?;
    stored(&dataset, 3, Status::Failed, (2_000, None)).await?;
    // Of an unfinished upload, only the announced size is known.
    stored(&dataset, 4, Status::Uploading, (9_000_000, None)).await?;
    for (number, sizes) in [(2, (3_000_000, Some(1_000_000))), (3, (1_000_000, None))] {
        stored(&dataset_of(&large).await?, number, Status::Ready, sizes).await?;
    }

    // The files of a failed import are removed, and those of a running one have not all arrived.
    for (number, status) in [(5, Status::Failed), (6, Status::Importing)] {
        stored(&dataset, number, status, (7_000_000, None)).await?;
        let version = numbered(&dataset, number).await?;
        attached(&version, 8_000_000).await?;
        imported(&version).await?;
    }
    let version = numbered(&dataset, 2).await?;
    attached(&version, 300).await?;
    attached(&version, 200).await?;

    app.get("/admin/storage")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("owners.total", 2)
        .equals("owners.data.0.email", large.email.as_str())
        .equals(
            "owners.data.0.used",
            json!({ "originals": "4 MB", "derived": "1 MB", "total": "5 MB" }),
        )
        .equals("owners.data.1.email", small.email.as_str())
        .equals(
            "owners.data.1.used",
            json!({ "originals": "3.5 KB", "derived": "500 bytes", "total": "4 KB" }),
        )
        .equals("total.total", "5 MB")
        .equals("unmeasured", 1);
    app.get(format!("/admin/accounts?search={}", small.email))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("users.data.0.stored", "4 KB");

    Ok(())
}

#[laravel::test]
async fn a_deleted_archive_of_photos_takes_no_storage(app: Application) -> laravel::Result<()> {
    let (admin, owner) = (administrator().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    // The photos and their copies count as what was made from the archive.
    stored(&dataset, 2, Status::Ready, (9_000_000, Some(3_000_000))).await?;
    let mut version = numbered(&dataset, 2).await?;
    update!(version {
        original_deleted_at: Some(laravel::now())
    })
    .await?;

    app.get("/admin/storage")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals(
            "owners.data.0.used",
            json!({ "originals": "0 bytes", "derived": "3 MB", "total": "3 MB" }),
        )
        .equals("total.total", "3 MB");
    Ok(())
}

#[laravel::test]
async fn an_empty_system_has_screens_too(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    for page in PAGES {
        app.get(page).acting_as(&admin).await.assert_ok();
    }
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("stored", "0 bytes")
        .equals("failed_this_week", 0);

    Ok(())
}

#[laravel::test]
async fn failed_conversions_name_the_owner_but_not_the_data(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let people = people().await?;
    stored(&people.dataset, 2, Status::Failed, (2_000, None)).await?;

    let page = app.get("/admin/conversions").acting_as(&admin).await;
    page.assert_inertia().equals("failures.total", 1);
    let text = page.text();
    assert!(text.contains(&people.owner.email));
    assert!(text.contains("This file has no coordinate system"));

    let version = DatasetVersion::query().first_or_fail().await?;
    for page in PAGES {
        let text = app.get(page).acting_as(&admin).await.text();
        for hidden in [
            &people.dataset.title,
            &people.dataset.id.to_string(),
            &version.id.to_string(),
            &version.original_name,
        ] {
            assert!(!text.contains(hidden), "{page} shows {hidden}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn the_reason_of_a_failed_import_stays_with_the_owner(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    let dataset = dataset_of(&user().await?).await?;
    stored(&dataset, 1, Status::Failed, (2_000, None)).await?;
    let mut version = numbered(&dataset, 1).await?;
    update!(version {
        failure_reason: "secret-site.tif is larger than Zenodo says.".to_owned(),
    })
    .await?;
    imported(&version).await?;

    let page = app.get("/admin/conversions").acting_as(&admin).await;
    page.assert_inertia()
        .equals("failures.total", 1)
        .equals("failures.data.0.imported", true)
        .equals("failures.data.0.reason", json!(null));
    assert!(!page.text().contains("secret-site"));

    Ok(())
}

#[laravel::test]
async fn the_second_page_of_a_search_keeps_the_search(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    User::factory().count(51).create().await?;

    app.get("/admin/accounts?search=example")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals(
            "users.next_page_url",
            format!("{}/admin/accounts?search=example&page=2", app.config().app.url),
        );

    Ok(())
}

#[laravel::test]
async fn an_account_number_that_cannot_exist_is_not_found(app: Application) -> laravel::Result<()> {
    let admin = administrator().await?;
    for id in ["-1", "999999999", "18446744073709551615", "abc"] {
        let address = format!("/admin/accounts/{id}/disabled");
        app.post(&address).acting_as(&admin).await.assert_not_found();
        app.delete(&address).acting_as(&admin).await.assert_not_found();
    }

    Ok(())
}
