//! When a request for access ends without an answer, and what is left of it.

mod support;

use app::mail::InvitationEmail;
use app::models::{AccessDecision, AccessRequest, AgreedAccess, Dataset, Grant, GrantRole, ProjectAccess, User};
use app::policies::Visitor;
use app::services::{access_requests, deletions, invitations, owners, projects};
use laravel::mail::{self};
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::levels::{offer_to_find, open};
use support::{dataset_of, in_days, staff, user, vector, version_of};

use support::asking::*;

/// Whether the one request is still open for its sender, and that it says nothing about a dataset that they cannot find.
async fn state_of(app: &Application, stranger: &User) -> String {
    let sent = listed(app, stranger, "sent").await;
    assert_eq!(sent.len(), 1);
    if sent[0]["state"] == "ended" {
        assert_eq!(sent[0]["dataset"], Value::Null);
    }
    sent[0]["state"].as_str().expect("a word").to_owned()
}

#[laravel::test]
async fn a_request_ends_when_nobody_can_ask_any_more(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    // Each way for a dataset to be hidden again, as its owner or someone else would do it.
    for way in ["switch", "project closed", "project deleted", "new owner", "deleted"] {
        let mail = mail::fake();
        let mut people = support::people().await?;
        version_of(&people.dataset).await?;
        support::member(&people.project, &people.owner, app::models::Role::Contributor, None).await?;
        let access = way.starts_with("project").then_some(ProjectAccess::Public);
        open(&people, None, access).await?;
        offer_to_find(&people.dataset).await?;
        people.dataset = Dataset::find_or_fail(people.dataset.id).await?;
        let (stranger, dataset) = (people.named("stranger"), &people.dataset);
        ask(&app, stranger, dataset).await.assert_redirect();
        assert_eq!(state_of(&app, stranger).await, "waiting", "{way}");

        match way {
            "switch" => {
                app.patch(format!("/datasets/{}/project", dataset.id))
                    .json(json!({ "agreed_access": null, "on_request": false }))
                    .acting_as(&people.owner)
                    .await
                    .assert_redirect();
            }
            "project closed" => {
                app.patch(format!("/projects/{}", people.project.id))
                    .json(json!({ "access": "shared" }))
                    .acting_as(people.named("project owner"))
                    .await
                    .assert_redirect();
            }
            "project deleted" => projects::delete(&people.project).await?,
            "new owner" => owners::hand_over(people.named("administrator"), dataset.id, &people.colleague).await?,
            _ => deletions::delete(dataset).await?,
        }
        assert_eq!(state_of(&app, stranger).await, "ended", "{way}");
        assert!(listed(&app, &people.owner, "waiting").await.is_empty(), "{way}");

        // It stays so when everyone can find the dataset again.
        if way != "deleted" {
            let request = AccessRequest::query()
                .filter(AccessRequest::user_id.eq(stranger.id))
                .first_or_fail()
                .await?;
            assert!(request.ended_at.is_some(), "{way}");
        }
        drop(mail);
    }

    Ok(())
}

#[laravel::test]
async fn a_request_ends_when_the_dataset_becomes_public_by_itself(app: Application) -> laravel::Result<()> {
    let (stranger, owner) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    // Offering it again needs a file whose content is known.
    let (_dir, file) = vector::cities();
    let mut version = vector::vector_version(&app, &dataset, &file).await?;
    update!(version {
        released_at: in_days(-3)
    })
    .await?;
    offer_to_find(&dataset).await?;
    let mut now = Dataset::find_or_fail(dataset.id).await?;
    update!(now {
        public_from: in_days(2)
    })
    .await?;
    ask(&app, &stranger, &dataset).await.assert_redirect();
    let request = only().await?.id;

    app.travel(3.days());
    assert!(listed(&app, &owner, "waiting").await.is_empty());
    assert_eq!(listed(&app, &stranger, "sent").await[0]["state"], "ended");
    answer(&app, &owner, request, json!({ "decision": "granted" }))
        .await
        .assert_invalid(&["decision"]);

    // It stays ended when the owner offers the dataset again.
    let url = format!("/datasets/{}/project", dataset.id);
    app.patch(&url)
        .json(json!({ "project": null, "agreed_access": null, "on_request": true }))
        .acting_as(&owner)
        .await
        .assert_redirect();
    assert_eq!(listed(&app, &stranger, "sent").await[0]["state"], "ended");
    assert!(only().await?.ended_at.is_some());

    Ok(())
}

/// Nothing runs on the day that opens a dataset, so the clean-up notices it.
#[laravel::test]
async fn a_request_that_a_day_ended_is_removed_later(app: Application) -> laravel::Result<()> {
    let (stranger, _, dataset) = offered().await?;
    let mut now = Dataset::find_or_fail(dataset.id).await?;
    update!(now {
        public_from: in_days(2)
    })
    .await?;
    ask(&app, &stranger, &dataset).await.assert_redirect();
    app.command("leftovers:clean").await.assert_successful();
    assert!(only().await?.ended_at.is_none());

    app.travel(3.days());
    app.command("leftovers:clean").await.assert_successful();
    assert!(only().await?.ended_at.is_some());
    app.travel(31.days());
    app.command("leftovers:clean").await.assert_successful();
    assert_eq!(AccessRequest::query().count().await?, 0);

    Ok(())
}

/// Otherwise granting would make a viewer of someone who became an editor meanwhile.
#[laravel::test]
async fn a_request_ends_when_the_owner_shares_the_dataset_with_them(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (stranger, owner, dataset) = offered().await?;
    ask(&app, &stranger, &dataset).await.assert_redirect();
    app.post(format!("/datasets/{}/grants", dataset.id))
        .form([("email", stranger.email.as_str()), ("role", "editor")])
        .acting_as(&owner)
        .await
        .assert_redirect();

    assert!(only().await?.ended_at.is_some());
    answer(&app, &owner, only().await?.id, json!({ "decision": "granted" }))
        .await
        .assert_invalid(&["decision"]);
    assert_eq!(Grant::query().first_or_fail().await?.role, GrantRole::Editor);

    // An invitation that they accept does the same, and granting ends one that is still open.
    let (invited, other) = (user().await?, user().await?);
    let offer = |email: String| {
        let (dataset, owner) = (dataset.clone(), owner.clone());
        async move {
            let offer = invitations::Offer {
                dataset: &dataset,
                owner: &owner,
                role: GrantRole::Editor,
                access_until: None,
            };
            invitations::invite(&email, Some(offer)).await
        }
    };
    offer(other.email.clone()).await?;
    ask(&app, &other, &dataset).await.assert_redirect();
    let request = AccessRequest::query()
        .filter(AccessRequest::user_id.eq(other.id))
        .first_or_fail()
        .await?;
    answer(&app, &owner, request.id, json!({ "decision": "granted" }))
        .await
        .assert_redirect();
    assert_eq!(app::models::Invitation::query().count().await?, 0);

    ask(&app, &invited, &dataset).await.assert_redirect();
    offer(invited.email.clone()).await?;
    let emails = mail.queued::<InvitationEmail>();
    let (_, token) = emails[1].mailable().url.split_once("token=").expect("a link");
    invitations::accept(token, None).await?;
    assert_eq!(listed(&app, &invited, "sent").await[0]["state"], "ended");

    Ok(())
}

#[laravel::test]
async fn a_disabled_account_gets_nothing_and_a_closed_one_leaves_nothing(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let (stranger, owner, dataset) = offered().await?;
    ask(&app, &stranger, &dataset).await.assert_redirect();
    let request = only().await?.id;

    let mut disabled = stranger.clone();
    update!(disabled {
        disabled_at: laravel::now()
    })
    .await?;
    assert!(listed(&app, &owner, "waiting").await.is_empty());
    answer(&app, &owner, request, json!({ "decision": "granted" }))
        .await
        .assert_not_found();
    // It may also happen between opening the page and answering.
    let visitor = Visitor::in_browser(Some(owner.clone()));
    let late = access_requests::decide(&visitor, &only().await?, AccessDecision::Granted, None, None).await;
    assert!(late.is_err());
    assert_eq!(Grant::query().count().await?, 0);

    app::services::accounts::close(&stranger).await?;
    assert_eq!(AccessRequest::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_owner_learns_who_is_staff_and_old_requests_go(app: Application) -> laravel::Result<()> {
    let (_, owner, dataset) = offered().await?;
    let colleague = staff(in_days(5), None).await?;
    ask(&app, &colleague, &dataset).await.assert_redirect();
    assert_eq!(listed(&app, &owner, "waiting").await[0]["is_staff"], true);

    let mut request = only().await?;
    update!(request { ended_at: in_days(-29) }).await?;
    app.command("leftovers:clean").await.assert_successful();
    let mut request = only().await?;
    update!(request { ended_at: in_days(-31) }).await?;
    app.command("leftovers:clean").await.assert_successful();
    assert_eq!(AccessRequest::query().count().await?, 0);

    // A dataset that is open to staff leaves them nothing to ask for.
    let mut open = Dataset::find_or_fail(dataset.id).await?;
    update!(open {
        agreed_access: AgreedAccess::Internal
    })
    .await?;
    ask(&app, &colleague, &dataset).await.assert_invalid(&["reason"]);

    Ok(())
}
