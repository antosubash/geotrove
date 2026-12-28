//! Administrators move a dataset to a new owner without seeing it.

mod support;

use app::http::handlers::grants::{self, NewGrant};
use app::mail::{DatasetMovedEmail, DatasetReceivedEmail};
use app::models::{
    AccessLog, Action, AgreedAccess, Dataset, DatasetKind, Grant, GrantRole, Invitation, ProjectAccess, Proposal, User,
};
use app::policies::Visitor;
use app::services::deletions;
use app::services::invitations::{self, Offer};
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;
use support::{administrator, dataset_of, editor, grant, in_days, people, project_of, user};

async fn hand_over(app: &Application, admin: &User, dataset: &Dataset, email: &str) -> TestResponse {
    app.patch(format!("/admin/datasets/{}/owner", dataset.id))
        .form([("email", email)])
        .acting_as(admin)
        .await
}

async fn status(app: &Application, person: &User, address: String) -> u16 {
    app.get(address).acting_as(person).await.status().as_u16()
}

#[laravel::test]
async fn the_new_owner_takes_over_and_the_old_one_loses_access(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, people, next) = (administrator().await?, people().await?, user().await?);
    let (old, dataset) = (&people.owner, &people.dataset);
    // Of the new owner's own access nothing is left over.
    editor(dataset, &next, in_days(1)).await?;

    let answer = hand_over(&app, &admin, dataset, &next.email.to_uppercase()).await;
    answer.assert_valid(&[]);
    assert!(!answer.text().contains(&dataset.title));

    let (page, log) = (
        format!("/datasets/{}", dataset.id),
        format!("/datasets/{}/log", dataset.id),
    );
    assert_eq!(status(&app, old, page.clone()).await, 404);
    assert_eq!(status(&app, &admin, page.clone()).await, 404);
    assert_eq!(status(&app, &next, page.clone()).await, 200);
    // Whom the old owner shared it with keeps it.
    assert_eq!(status(&app, &people.colleague, page).await, 200);
    let theirs = Grant::dataset_id.eq(dataset.id) & Grant::user_id.eq(next.id);
    assert!(!Grant::query().filter(theirs).exists().await?);

    let shown = app.get(log).acting_as(&next).await;
    let lines = shown.assert_inertia().page().props["entries"]["data"].clone();
    let line = lines
        .as_array()
        .expect("a list")
        .iter()
        .find(|line| line["action"] == "owner_change");
    assert_eq!(
        line.expect("a line")["details"],
        json!({
            "by": admin.name_and_address(), "kind": "owner_changed", "from": old.name, "from_email": old.email,
            "to": next.name, "to_email": next.email,
        })
    );

    let told = mail.queued::<DatasetMovedEmail>();
    assert_eq!(told.len(), 1);
    assert!(told[0].has_to(&old.email));
    assert_eq!(told[0].mailable().title, dataset.title);
    assert_eq!(
        (&told[0].mailable().admin.email, &told[0].mailable().owner.email),
        (&admin.email, &next.email)
    );
    let told = mail.queued::<DatasetReceivedEmail>();
    assert_eq!(told.len(), 1);
    assert!(told[0].has_to(&next.email));

    Ok(())
}

/// Otherwise an administrator could read a dataset of someone they disabled first, and nobody would hear of it.
#[laravel::test]
async fn an_old_owner_whose_account_is_disabled_is_told_too(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, mut old, next) = (administrator().await?, user().await?, user().await?);
    let dataset = dataset_of(&old).await?;
    update!(old {
        disabled_at: laravel::now()
    })
    .await?;

    hand_over(&app, &admin, &dataset, &next.email).await.assert_valid(&[]);
    assert!(mail.queued::<DatasetMovedEmail>()[0].has_to(&old.email));

    Ok(())
}

#[laravel::test]
async fn it_moves_only_to_another_working_account_and_never_to_the_administrator(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, owner) = (administrator().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let unverified = User::factory().unverified().create().await?;
    let mut disabled = user().await?;
    update!(disabled {
        disabled_at: laravel::now()
    })
    .await?;

    for email in [
        "",
        "nobody@example.org",
        &unverified.email,
        &disabled.email,
        &admin.email,
    ] {
        hand_over(&app, &admin, &dataset, email)
            .await
            .assert_invalid(&["email"]);
    }
    assert_eq!(Dataset::find_or_fail(dataset.id).await?.owner_id, owner.id);
    assert_eq!(AccessLog::query().count().await?, 0);
    assert!(mail.queued::<DatasetMovedEmail>().is_empty());

    Ok(())
}

/// Nothing is written down when nothing moves, so the answer must not tell who owns a dataset.
#[laravel::test]
async fn the_owner_of_a_dataset_cannot_be_guessed(app: Application) -> laravel::Result<()> {
    let (admin, owner) = (administrator().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let mut missing = dataset.clone();
    missing.id = laravel::str::uuid7();

    let own = hand_over(&app, &admin, &dataset, &owner.email).await;
    let none = hand_over(&app, &admin, &missing, &owner.email).await;
    own.assert_invalid(&["dataset"]);
    assert_eq!(own.session("errors"), none.session("errors"));
    assert_eq!(own.status(), none.status());

    Ok(())
}

/// A date and invitations were the old owner's decision, and would open the dataset later without anyone deciding it.
#[laravel::test]
async fn what_would_open_it_later_ends_and_what_is_open_stays(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, owner, next) = (administrator().await?, user().await?, user().await?);
    for (agreed, date, public, ended) in [
        (None, in_days(1), false, true),
        (None, in_days(-1), true, false),
        (Some(AgreedAccess::Public), None, true, false),
        (None, None, false, false),
    ] {
        let mut dataset = dataset_of(&owner).await?;
        update!(dataset {
            agreed_access: agreed,
            public_from: date,
        })
        .await?;
        create!(Invitation {
            dataset_id: dataset.id,
            email: "invited@example.org",
            token_hash: laravel::str::uuid7().to_string(),
            invited_by: owner.id,
            expires_at: laravel::now().plus(1.days()),
        })
        .await?;

        create!(Proposal {
            user_id: owner.id,
            dataset_id: dataset.id,
            token_id: 1,
            change: json!({ "kind": "publish" }),
            expires_at: laravel::now().plus(1.days()),
        })
        .await?;

        hand_over(&app, &admin, &dataset, &next.email).await.assert_valid(&[]);
        assert_eq!(Proposal::query().count().await?, 0);
        let told = mail.queued::<DatasetReceivedEmail>();
        assert_eq!(told.last().expect("an email").mailable().date_ended, ended);
        assert_eq!(Invitation::query().count().await?, 0);
        app.travel(2.days());
        let page = app.get(format!("/datasets/{}", dataset.id)).await;
        assert_eq!(page.status() == 200, public, "{agreed:?} {date:?}");
    }

    Ok(())
}

#[laravel::test]
async fn moving_it_twice_at_once_writes_every_step(app: Application) -> laravel::Result<()> {
    let (admin, owner, one, two) = (administrator().await?, user().await?, user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &one, None).await?;

    let (first, second) = tokio::join!(
        hand_over(&app, &admin, &dataset, &one.email),
        hand_over(&app, &admin, &dataset, &two.email),
    );
    first.assert_valid(&[]);
    second.assert_valid(&[]);
    let rows = AccessLog::query()
        .filter(AccessLog::action.eq(Action::OwnerChange))
        .order_by(AccessLog::id.asc())
        .get()
        .await?;
    let steps: Vec<_> = rows.iter().map(|row| json!(row.details)).collect();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0]["from"], owner.name.as_str());
    assert_eq!(steps[1]["from"], steps[0]["to"]);

    Ok(())
}

/// The old owner may own the project, and could open the dataset again without asking the new one.
#[laravel::test]
async fn what_the_project_does_not_allow_yet_is_no_longer_agreed(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, people, next) = (administrator().await?, people().await?, user().await?);
    let mut project = project_of(&people.owner, ProjectAccess::Private).await?;
    for (access, agreed, date, kept, narrowed) in [
        (ProjectAccess::Private, Some(AgreedAccess::Public), None, None, true),
        (ProjectAccess::Private, None, in_days(-1), None, true),
        (
            ProjectAccess::Shared,
            Some(AgreedAccess::Internal),
            None,
            Some(AgreedAccess::Shared),
            true,
        ),
        (
            ProjectAccess::Public,
            Some(AgreedAccess::Internal),
            None,
            Some(AgreedAccess::Internal),
            false,
        ),
    ] {
        update!(project { access: access }).await?;
        let mut dataset = dataset_of(&people.owner).await?;
        update!(dataset {
            project_id: project.id,
            agreed_access: agreed,
            public_from: date,
        })
        .await?;

        hand_over(&app, &admin, &dataset, &next.email).await.assert_valid(&[]);
        update!(project {
            access: ProjectAccess::Public
        })
        .await?;
        let moved = Dataset::find_or_fail(dataset.id).await?;
        assert_eq!(moved.agreed_now(), (kept, None), "{access:?} {agreed:?} {date:?}");
        let page = app.get(format!("/datasets/{}", dataset.id)).await;
        assert_eq!(page.status(), 404, "{access:?} {agreed:?} {date:?}");
        let told = mail.queued::<DatasetReceivedEmail>();
        assert_eq!(told.last().expect("an email").mailable().narrowed, narrowed);
    }

    Ok(())
}

/// Their request passed its first check while the dataset was still theirs. These get it as it was then.
#[laravel::test]
async fn what_the_old_owner_began_before_the_move_is_refused(app: Application) -> laravel::Result<()> {
    let _app = app;
    let (owner, next) = (user().await?, user().await?);
    let before = dataset_of(&owner).await?;
    let grant = grant(&before, &user().await?, None).await?;
    let mut dataset = before.clone();
    update!(dataset { owner_id: next.id }).await?;

    let refused = |done: laravel::Result<()>| assert_eq!(done.expect_err("not theirs any more").status(), 404);
    refused(deletions::delete(&before).await);
    refused(
        grants::take_back(
            &Visitor::in_browser(Some(owner.clone())),
            &before,
            i64::try_from(grant.id)?,
        )
        .await,
    );
    let form = NewGrant {
        email: Some(user().await?.email),
        group: None,
        role: GrantRole::Viewer,
        expires_at: None,
    };
    let given = grants::give_to(&Visitor::in_browser(Some(owner.clone())), &before, &form).await;
    refused(given.map(|_| ()));
    let offer = Offer {
        dataset: &before,
        owner: &owner,
        role: GrantRole::Viewer,
        access_until: None,
    };
    refused(invitations::invite("new@example.org", Some(offer)).await);

    assert!(Dataset::find(before.id).await?.is_some());
    assert_eq!(Grant::query().count().await?, 1);
    assert_eq!(Invitation::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn both_owners_of_a_moved_collection_read_that_it_is_one(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, old, next) = (administrator().await?, user().await?, user().await?);
    let mut dataset = dataset_of(&old).await?;
    update!(dataset {
        kind: DatasetKind::Images
    })
    .await?;

    hand_over(&app, &admin, &dataset, &next.email).await.assert_valid(&[]);

    let moved = &mail.queued::<DatasetMovedEmail>()[0];
    assert_eq!(moved.subject(), "Your collection has a new owner");
    let received = &mail.queued::<DatasetReceivedEmail>()[0];
    assert_eq!(received.subject(), "You own a collection now");
    for text in [moved.html(), received.html()] {
        let text = text.expect("a page");
        assert!(text.contains("collection") && !text.contains("dataset “"), "{text}");
    }

    Ok(())
}

#[laravel::test]
async fn both_owners_of_a_moved_collection_read_that_in_german(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (admin, mut old, mut next) = (administrator().await?, user().await?, user().await?);
    update!(old {
        locale: Some("de".to_owned())
    })
    .await?;
    update!(next {
        locale: Some("de".to_owned())
    })
    .await?;
    let mut dataset = dataset_of(&old).await?;
    update!(dataset {
        kind: DatasetKind::Images,
        public_from: in_days(30)
    })
    .await?;

    hand_over(&app, &admin, &dataset, &next.email).await.assert_valid(&[]);

    let (moved, received) = (
        mail.queued::<DatasetMovedEmail>(),
        mail.queued::<DatasetReceivedEmail>(),
    );
    let moved = moved[0].html().expect("a page");
    assert!(moved.contains("Sie können die Sammlung nicht mehr ändern"), "{moved}");
    let received = received[0].html().expect("a page");
    assert!(received.contains("an dem die Sammlung öffentlich wird"), "{received}");

    Ok(())
}
