//! Administrators open private data for one hour, and its owner sees that and why.

mod support;

use std::path::Path;

use app::mail::DatasetOpenedEmail;
use app::models::{AccessLog, Action, AdminOpening, Dataset, DatasetKind, DatasetVersion, User};
use app::policies::Visitor;
use app::services::tokens::Holder;
use laravel::mail;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::assistants::token;
use support::proposals::Scene;
use support::{administrator, dataset_of, people, user, version_of, version_with};

const REASON: &str = "The owner is ill, and a paper needs the numbers.";
const ELEVATION: &str = "../tests/data/elevation-float32.tif";

async fn open(app: &Application, admin: &User, dataset: &Dataset, reason: &str) -> TestResponse {
    app.post(format!("/admin/datasets/{}/openings", dataset.id))
        .form([("reason", reason)])
        .acting_as(admin)
        .await
}

fn page(dataset: &Dataset) -> String {
    format!("/datasets/{}", dataset.id)
}

async fn status(app: &Application, person: &User, address: &str) -> u16 {
    app.get(address).acting_as(person).await.status().as_u16()
}

async fn log(app: &Application, owner: &User, dataset: &Dataset) -> Vec<Value> {
    let shown = app.get(format!("{}/log", page(dataset))).acting_as(owner).await;

    shown.assert_inertia().page().props["entries"]["data"]
        .as_array()
        .expect("a list")
        .clone()
}

#[laravel::test]
async fn the_owner_sees_the_reason_before_anything_is_opened(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (mut admin, people) = (administrator().await?, people().await?);
    let (owner, dataset) = (&people.owner, &people.dataset);
    let version = version_with(&app, dataset, "a.tif", Path::new(ELEVATION)).await?;
    let file = format!("/versions/{}/download", version.id);
    assert_eq!(status(&app, &admin, &page(dataset)).await, 404);
    assert_eq!(status(&app, &admin, &file).await, 404);
    assert!(log(&app, owner, dataset).await.is_empty());

    let answer = open(&app, &admin, dataset, &format!("  {REASON} ")).await;
    answer.assert_redirect_to(page(dataset));
    assert!(!answer.text().contains(&dataset.title));
    let lines = log(&app, owner, dataset).await;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["action"], "admin_open");
    let told = mail.queued::<DatasetOpenedEmail>();
    assert_eq!(told.len(), 1);
    assert!(told[0].has_to(&owner.email));
    assert_eq!(
        (&told[0].mailable().admin.email, told[0].mailable().reason.as_str()),
        (&admin.email, REASON)
    );
    // Taking the name of somebody else for a moment does not help.
    let details = json!({ "by": admin.name_and_address(), "kind": "opened", "reason": REASON });
    update!(admin { name: "Someone Else" }).await?;
    assert_eq!(log(&app, owner, dataset).await[0]["details"], details);
    assert_eq!(lines[0]["details"], details);

    assert_eq!(status(&app, &admin, &page(dataset)).await, 200);
    assert_eq!(status(&app, &admin, &file).await, 200);
    let actions: Vec<_> = AccessLog::query()
        .filter(AccessLog::user_id.eq(admin.id))
        .order_by(AccessLog::id.asc())
        .get()
        .await?
        .iter()
        .map(|line| line.action)
        .collect();
    assert_eq!(actions, [Action::AdminOpen, Action::Open, Action::Download]);

    Ok(())
}

#[laravel::test]
async fn it_lasts_one_hour(app: Application) -> laravel::Result<()> {
    let (admin, owner) = (administrator().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let version = version_of(&dataset).await?;
    open(&app, &admin, &dataset, REASON).await.assert_valid(&[]);

    let mut opening = AdminOpening::query().first_or_fail().await?;
    let lasts = opening.expires_at - opening.created_at;
    assert!((3595..=3600).contains(&lasts.as_secs()), "{lasts:?}");
    let shown = app.get(page(&dataset)).acting_as(&admin).await;
    assert_eq!(
        shown.assert_inertia().page().props["viewer"]["opened_until"],
        json!(opening.expires_at)
    );
    let shown = app.get(page(&dataset)).acting_as(&owner).await;
    assert_eq!(
        shown.assert_inertia().page().props["viewer"]["opened_until"],
        Value::Null
    );

    // A long download checks this before each part.
    let visitor = Visitor::in_browser(Some(admin.clone()));
    DatasetVersion::still_served(&visitor, version.id).await?;
    update!(opening {
        expires_at: laravel::now()
    })
    .await?;
    assert_eq!(status(&app, &admin, &page(&dataset)).await, 404);
    let ended = DatasetVersion::still_served(&visitor, version.id).await;
    assert_eq!(ended.expect_err("the hour is over").status(), 404);
    // Another reason opens it again.
    open(&app, &admin, &dataset, "Once more").await.assert_valid(&[]);
    assert_eq!(status(&app, &admin, &page(&dataset)).await, 200);
    assert_eq!(log(&app, &owner, &dataset).await.len(), 3);

    Ok(())
}

#[laravel::test]
async fn it_needs_a_reason(app: Application) -> laravel::Result<()> {
    let (admin, owner) = (administrator().await?, user().await?);
    let dataset = dataset_of(&owner).await?;

    for reason in ["", "   ", "\n", &"a".repeat(501)] {
        open(&app, &admin, &dataset, reason).await.assert_invalid(&["reason"]);
    }
    assert_eq!(AdminOpening::query().count().await?, 0);
    assert_eq!(AccessLog::query().count().await?, 0);
    assert_eq!(status(&app, &admin, &page(&dataset)).await, 404);

    Ok(())
}

/// An answer without a line in the log must not tell anything, also not that a dataset exists.
#[laravel::test]
async fn what_cannot_be_opened_answers_like_what_does_not_exist(app: Application) -> laravel::Result<()> {
    let (admin, owner) = (administrator().await?, user().await?);
    let (mut photos, own) = (dataset_of(&owner).await?, dataset_of(&admin).await?);
    update!(photos {
        kind: DatasetKind::Images
    })
    .await?;
    let mut missing = photos.clone();
    missing.id = laravel::str::uuid7();

    let none = open(&app, &admin, &missing, REASON).await;
    none.assert_invalid(&["opening"]);
    for dataset in [&photos, &own] {
        let refused = open(&app, &admin, dataset, REASON).await;
        assert_eq!(refused.session("errors"), none.session("errors"));
        assert_eq!(refused.status(), none.status());
    }
    assert_eq!(AdminOpening::query().count().await?, 0);

    // Also not if a collection was opened in some other way.
    laravel::model::create!(AdminOpening {
        user_id: admin.id,
        dataset_id: photos.id,
        reason: REASON,
        expires_at: laravel::now().plus(1.hours()),
    })
    .await?;
    assert_eq!(status(&app, &admin, &page(&photos)).await, 404);

    Ok(())
}

#[laravel::test]
async fn it_never_counts_for_a_token(app: Application) -> laravel::Result<()> {
    let (admin, owner) = (administrator().await?, user().await?);
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    version_of(&dataset).await?;
    open(&app, &admin, &dataset, REASON).await.assert_valid(&[]);

    for holder in [Holder::Script, Holder::Assistant] {
        let token = token(&admin, holder).await?;
        app.get(format!("/api/datasets/{}", dataset.id))
            .token(token.plain_text())
            .await
            .assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn it_ends_with_the_role_and_with_the_account(app: Application) -> laravel::Result<()> {
    let (mut admin, owner) = (administrator().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    open(&app, &admin, &dataset, REASON).await.assert_valid(&[]);
    let visitor = Visitor::in_browser(Some(admin.clone()));
    let sees = async |visitor: &Visitor| {
        Dataset::query()
            .filter(Dataset::visible_to(&visitor.reload().await?))
            .exists()
            .await
    };
    assert!(sees(&visitor).await?);

    update!(admin { is_admin: false }).await?;
    assert_eq!(status(&app, &admin, &page(&dataset)).await, 404);
    // As a long download checks it.
    assert!(!sees(&visitor).await?);

    update!(admin {
        is_admin: true,
        disabled_at: laravel::now(),
    })
    .await?;
    assert!(!sees(&visitor).await?);

    Ok(())
}

/// The owner decides about a change by who sees the dataset, and that has just changed.
#[laravel::test]
async fn an_owner_looks_again_at_what_an_assistant_proposed(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let admin = administrator().await?;
    let scene = Scene::new(app).await?;
    let url = scene.share(&scene.grace.email).await;
    let seen = scene.page(&url).await["seen"].clone();

    open(&scene.app, &admin, &scene.dataset, REASON).await.assert_valid(&[]);
    scene.confirm(&url, &seen).await.assert_invalid(&["seen"]);
    assert!(!scene.grace_sees_it().await);

    let seen = scene.page(&url).await["seen"].clone();
    scene.confirm(&url, &seen).await.assert_valid(&[]);
    assert!(scene.grace_sees_it().await);

    Ok(())
}
