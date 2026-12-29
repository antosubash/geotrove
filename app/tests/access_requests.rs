//! Asking the owner of a dataset for access, and what the owner answers.

mod support;

use std::num::NonZeroU32;

use app::mail::{AccessAnsweredEmail, AccessRequestedEmail, DatasetSharedEmail};
use app::models::{AccessDecision, AccessRequest, AgreedAccess, Dataset, Grant, GrantRole, ProjectAccess, User};
use app::policies::Visitor;
use app::services::{access_requests, deletions, invitations, owners, projects};
use app::settings;
use laravel::feature;
use laravel::mail::{self, MailFake};
use laravel::model::update;
use laravel::queue;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use support::levels::{offer_to_find, open};
use support::{administrator, comparable, dataset_of, grant, in_days, staff, user, version_of};

const TERMS: &str = "Only for research.\nDo not pass it on.";

/// Someone who does not see the dataset, its owner, and the dataset that everyone may find.
async fn offered() -> laravel::Result<(User, User, Dataset)> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    version_of(&dataset).await?;
    offer_to_find(&dataset).await?;

    Ok((user().await?, owner, dataset))
}

async fn write_terms(dataset: &Dataset, terms: &str) -> laravel::Result<()> {
    let mut dataset = Dataset::find_or_fail(dataset.id).await?;
    update!(dataset {
        terms: Some(terms.to_owned())
    })
    .await
}

fn ask_with(app: &Application, person: &User, dataset: &Dataset, form: Value) -> TestRequest {
    app.post(format!("/datasets/{}/access-requests", dataset.id))
        .json(form)
        .acting_as(person)
}

fn ask(app: &Application, person: &User, dataset: &Dataset) -> TestRequest {
    ask_with(app, person, dataset, json!({ "reason": "For my thesis" }))
}

async fn only() -> laravel::Result<AccessRequest> {
    let mut all = AccessRequest::query().get().await?;
    assert_eq!(all.len(), 1);

    Ok(all.remove(0))
}

fn answer(app: &Application, owner: &User, request: Uuid, form: Value) -> TestRequest {
    app.post(format!("/access-requests/{request}/decision"))
        .json(form)
        .acting_as(owner)
}

async fn status_for(app: &Application, person: &User, dataset: &Dataset) -> TestResponse {
    app.get(format!("/datasets/{}", dataset.id)).acting_as(person).await
}

/// What the page of a dataset says about asking, to someone who can only find it.
async fn asking(app: &Application, person: &User, dataset: &Dataset) -> Value {
    let page = status_for(app, person, dataset).await;
    page.assert_inertia().component("datasets/found").page().props["asking"].clone()
}

/// One of the lists of a person.
async fn listed(app: &Application, person: &User, view: &str) -> Vec<Value> {
    let page = app.get(format!("/access-requests?view={view}")).acting_as(person).await;
    let props = page
        .assert_inertia()
        .component("access-requests/index")
        .page()
        .props
        .clone();
    assert_eq!(props["view"], view);
    props["requests"]["data"].as_array().expect("a list").clone()
}

fn times(mail: &MailFake) -> (usize, usize) {
    (
        mail.sent::<AccessRequestedEmail>().len(),
        mail.sent::<AccessAnsweredEmail>().len(),
    )
}

#[laravel::test]
async fn a_stranger_asks_and_opens_the_dataset_once_its_owner_agrees(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (stranger, owner, dataset) = offered().await?;
    assert_eq!(asking(&app, &stranger, &dataset).await["state"], "open");

    ask(&app, &stranger, &dataset).await.assert_redirect();
    mail.assert_sent_to::<AccessRequestedEmail>(&owner);
    let text = mail.sent::<AccessRequestedEmail>()[0]
        .html()
        .expect("a page")
        .to_owned();
    assert!(text.contains(&stranger.name) && text.contains(&dataset.title), "{text}");
    assert_eq!(asking(&app, &stranger, &dataset).await["state"], "waiting");

    let waiting = listed(&app, &owner, "waiting").await;
    assert_eq!(waiting.len(), 1);
    let request = only().await?;
    assert_eq!(waiting[0]["id"], request.id.to_string());
    assert_eq!(waiting[0]["name"], stranger.name);
    assert_eq!(waiting[0]["email"], stranger.email);
    assert_eq!(waiting[0]["is_staff"], false);
    assert_eq!(waiting[0]["reason"], "For my thesis");
    let menu = app.get("/access-requests").acting_as(&owner).await;
    assert_eq!(menu.assert_inertia().page().props["requests_waiting"], 1);

    let until = in_days(7).expect("a time");
    answer(
        &app,
        &owner,
        request.id,
        json!({ "decision": "granted", "expires_at": until, "answer": "Good luck" }),
    )
    .await
    .assert_redirect();

    status_for(&app, &stranger, &dataset)
        .await
        .assert_inertia()
        .component("datasets/show");
    let grants = Grant::query().get().await?;
    assert_eq!(grants.len(), 1);
    assert_eq!(
        (grants[0].user_id, grants[0].role),
        (Some(stranger.id), GrantRole::Viewer)
    );
    assert!(grants[0].expires_at.is_some());
    mail.assert_sent_to::<AccessAnsweredEmail>(&stranger);
    let text = mail.sent::<AccessAnsweredEmail>()[0].html().expect("a page").to_owned();
    assert!(text.contains("Good luck") && text.contains(&dataset.title), "{text}");
    // One email about it is enough.
    mail.assert_sent_times::<DatasetSharedEmail>(0);

    let sent = listed(&app, &stranger, "sent").await;
    assert_eq!(sent[0]["state"], "granted");
    assert_eq!(sent[0]["answer"], "Good luck");
    assert_eq!(sent[0]["dataset"]["title"], dataset.title);
    assert!(listed(&app, &owner, "waiting").await.is_empty());
    assert_eq!(listed(&app, &owner, "answered").await.len(), 1);

    app.travel(8.days());
    assert_eq!(asking(&app, &stranger, &dataset).await["state"], "open");

    Ok(())
}

#[laravel::test]
async fn whoever_sees_the_dataset_or_waits_cannot_ask(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (stranger, owner, dataset) = offered().await?;
    let colleague = user().await?;
    grant(&dataset, &colleague, None).await?;

    for person in [&colleague, &owner] {
        ask(&app, person, &dataset).await.assert_invalid(&["reason"]);
    }
    ask(&app, &stranger, &dataset).await.assert_redirect();
    ask(&app, &stranger, &dataset).await.assert_invalid(&["reason"]);
    assert_eq!(times(&mail), (1, 0));

    // Guests cannot ask yet, nor can someone whose address nobody has confirmed.
    let form = json!({ "reason": "For my thesis" });
    app.post(format!("/datasets/{}/access-requests", dataset.id))
        .json(form.clone())
        .await
        .assert_invalid(&["reason"]);
    let mut unverified = user().await?;
    update!(unverified {
        email_verified_at: None::<laravel::time::Timestamp>
    })
    .await?;
    ask(&app, &unverified, &dataset).await.assert_invalid(&["reason"]);
    only().await?;

    Ok(())
}

#[laravel::test]
async fn a_reason_is_needed_and_has_an_end(app: Application) -> laravel::Result<()> {
    let (stranger, owner, dataset) = offered().await?;

    for reason in ["", &"a".repeat(1001)] {
        ask_with(&app, &stranger, &dataset, json!({ "reason": reason }))
            .await
            .assert_invalid(&["reason"]);
    }
    ask(&app, &stranger, &dataset).await.assert_redirect();
    let request = only().await?.id;
    for (form, field) in [
        (json!({}), "decision"),
        (
            json!({ "decision": "granted", "expires_at": in_days(-1) }),
            "expires_at",
        ),
        (json!({ "decision": "refused", "answer": "a".repeat(1001) }), "answer"),
    ] {
        answer(&app, &owner, request, form).await.assert_invalid(&[field]);
    }
    assert_eq!(only().await?.decision, None);

    Ok(())
}

#[laravel::test]
async fn after_a_refusal_they_can_ask_again_30_days_later(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (stranger, owner, dataset) = offered().await?;
    ask(&app, &stranger, &dataset).await.assert_redirect();

    let refusal = json!({ "decision": "refused", "answer": "Not yet published" });
    answer(&app, &owner, only().await?.id, refusal).await.assert_redirect();
    assert_eq!(Grant::query().count().await?, 0);
    let text = mail.sent::<AccessAnsweredEmail>()[0].html().expect("a page").to_owned();
    assert!(text.contains("Not yet published"), "{text}");
    let now = asking(&app, &stranger, &dataset).await;
    assert_eq!(now["state"], "refused");
    assert_eq!(now["answer"], "Not yet published");
    ask(&app, &stranger, &dataset).await.assert_invalid(&["reason"]);

    app.travel(29.days());
    ask(&app, &stranger, &dataset).await.assert_invalid(&["reason"]);
    app.travel(2.days());
    ask(&app, &stranger, &dataset).await.assert_redirect();
    assert_eq!(times(&mail), (2, 1));

    Ok(())
}

/// Laravel's tests share one connection, so the second decision comes with the request as it was before the first.
#[laravel::test]
async fn two_decisions_make_one_grant_and_one_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (stranger, owner, dataset) = offered().await?;
    ask(&app, &stranger, &dataset).await.assert_redirect();
    let request = only().await?;
    let visitor = Visitor::in_browser(Some(owner.clone()));
    let decide = |decision| access_requests::decide(&visitor, &request, decision, None, None);

    decide(AccessDecision::Granted).await?;
    let second = decide(AccessDecision::Refused).await;
    assert_eq!(second.expect_err("answered already").status(), 422);

    assert_eq!(only().await?.decision, Some(AccessDecision::Granted));
    assert_eq!(Grant::query().count().await?, 1);
    assert_eq!(times(&mail), (1, 1));
    answer(&app, &owner, request.id, json!({ "decision": "refused" }))
        .await
        .assert_invalid(&["decision"]);

    Ok(())
}

#[laravel::test]
async fn what_cannot_be_found_answers_like_nothing_at_all(app: Application) -> laravel::Result<()> {
    let (stranger, owner, dataset) = offered().await?;
    let hidden = dataset_of(&owner).await?;
    let missing = laravel::str::uuid7();

    let mut answers = Vec::new();
    for id in [hidden.id, missing] {
        // Also with a form that is wrong.
        for form in [json!({ "reason": "For my thesis" }), json!({})] {
            let url = format!("/datasets/{id}/access-requests");
            let response = app.post(&url).json(form).acting_as(&stranger).await;
            response.assert_not_found();
            answers.push(comparable(&response, &id.to_string()));
        }
    }
    assert!(answers.iter().all(|one| one == &answers[0]));

    // Nor can anyone but the owner answer, or anyone but the sender take it back.
    ask(&app, &stranger, &dataset).await.assert_redirect();
    let request = only().await?.id;
    let editor = user().await?;
    Grant::give(dataset.id, editor.id, GrantRole::Editor, None).await?;
    for person in [&stranger, &editor, &administrator().await?] {
        answer(&app, person, request, json!({ "decision": "granted" }))
            .await
            .assert_not_found();
    }
    for person in [&owner, &editor] {
        app.delete(format!("/access-requests/{request}"))
            .acting_as(person)
            .await
            .assert_not_found();
        assert!(listed(&app, person, "sent").await.is_empty());
    }
    assert!(listed(&app, &editor, "waiting").await.is_empty());

    Ok(())
}

#[laravel::test]
async fn whoever_asks_accepts_the_terms_as_they_are_now(app: Application) -> laravel::Result<()> {
    let (stranger, owner, dataset) = offered().await?;
    write_terms(&dataset, TERMS).await?;
    assert_eq!(asking(&app, &stranger, &dataset).await["terms"], TERMS);
    let form = |terms: &str, accepted: bool| json!({ "reason": "Thesis", "terms": terms, "accepted": accepted });

    ask(&app, &stranger, &dataset).await.assert_invalid(&["accepted"]);
    ask_with(&app, &stranger, &dataset, form(TERMS, false))
        .await
        .assert_invalid(&["accepted"]);
    ask_with(&app, &stranger, &dataset, form("Older ones", true))
        .await
        .assert_invalid(&["accepted"]);
    assert_eq!(AccessRequest::query().count().await?, 0);

    ask_with(&app, &stranger, &dataset, form(TERMS, true))
        .await
        .assert_redirect();
    write_terms(&dataset, "Newer ones").await?;
    let request = only().await?;
    assert_eq!(request.terms.as_deref(), Some(TERMS));
    assert!(request.terms_accepted_at.is_some());
    assert_eq!(listed(&app, &owner, "waiting").await[0]["terms"], TERMS);

    Ok(())
}

#[laravel::test]
async fn the_owner_writes_the_terms_beside_the_switch(app: Application) -> laravel::Result<()> {
    let (_, owner, dataset) = offered().await?;
    let url = format!("/datasets/{}/project", dataset.id);
    let save = |terms: Value| {
        let wish = json!({ "project": "", "agreed_access": null, "on_request": true, "terms": terms });
        app.patch(&url).json(wish).acting_as(&owner)
    };
    let stored = async || Ok::<_, laravel::Error>(Dataset::find_or_fail(dataset.id).await?.terms);

    save(json!(TERMS)).await.assert_redirect();
    assert_eq!(stored().await?.as_deref(), Some(TERMS));
    let page = app.get(&url).acting_as(&owner).await;
    assert_eq!(page.assert_inertia().page().props["dataset"]["terms"], TERMS);

    save(json!("a".repeat(5001))).await.assert_invalid(&["terms"]);
    save(json!("")).await.assert_redirect();
    assert_eq!(stored().await?, None);
    save(json!(TERMS)).await.assert_redirect();
    // Left out, they stay.
    app.patch(&url)
        .json(json!({ "project": "", "agreed_access": null, "on_request": false }))
        .acting_as(&owner)
        .await
        .assert_redirect();
    assert_eq!(stored().await?.as_deref(), Some(TERMS));

    Ok(())
}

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
    let (stranger, owner, dataset) = offered().await?;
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

    Ok(())
}

/// Otherwise granting would make a viewer of someone who became an editor meanwhile.
#[laravel::test]
async fn a_request_ends_when_the_owner_shares_the_dataset_with_them(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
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
    access_requests::end_for(dataset.id, invited.id).await?;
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
async fn the_limit_for_a_day_holds_over_all_datasets(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    feature::activate_with(settings::access_requests_per_day, NonZeroU32::new(2).expect("two")).await?;
    let (stranger, owner, first) = offered().await?;
    let mut datasets = vec![first];
    for _ in 0..2 {
        let dataset = dataset_of(&owner).await?;
        offer_to_find(&dataset).await?;
        datasets.push(dataset);
    }

    ask(&app, &stranger, &datasets[0]).await.assert_redirect();
    ask(&app, &stranger, &datasets[1]).await.assert_redirect();
    // Taking one back gives nothing back.
    let request = AccessRequest::query().first_or_fail().await?;
    app.delete(format!("/access-requests/{}", request.id))
        .acting_as(&stranger)
        .await
        .assert_redirect();
    assert_eq!(listed(&app, &stranger, "sent").await.len(), 1);
    ask(&app, &stranger, &datasets[2]).await.assert_invalid(&["reason"]);
    ask(&app, &user().await?, &datasets[2]).await.assert_redirect();
    assert_eq!(times(&mail).0, 3);

    Ok(())
}

/// Otherwise they could ask again at once.
#[laravel::test]
async fn an_answered_request_cannot_be_taken_back(app: Application) -> laravel::Result<()> {
    let (stranger, owner, dataset) = offered().await?;
    ask(&app, &stranger, &dataset).await.assert_redirect();
    let request = only().await?.id;
    answer(&app, &owner, request, json!({ "decision": "refused" }))
        .await
        .assert_redirect();

    app.delete(format!("/access-requests/{request}"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    only().await?;

    Ok(())
}

#[laravel::test]
async fn emails_follow_the_switch_and_name_only_what_may_be_known(app: Application) -> laravel::Result<()> {
    let (stranger, owner, dataset) = offered().await?;
    let mut quiet = owner.clone();
    update!(quiet { wants_emails: false }).await?;
    {
        let mail = mail::fake();
        ask(&app, &stranger, &dataset).await.assert_redirect();
        assert_eq!(times(&mail), (0, 0));
    }

    // The owner hides the dataset while the answer waits in the queue.
    let mail = mail::fake();
    let request = only().await?;
    {
        let _queue = queue::fake();
        answer(&app, &owner, request.id, json!({ "decision": "refused" }))
            .await
            .assert_redirect();
    }
    let mut hidden = Dataset::find_or_fail(dataset.id).await?;
    update!(hidden {
        title: "A new secret",
        on_request: false
    })
    .await?;
    app::jobs::TellAboutAnswer { request_id: request.id }
        .dispatch_sync()
        .await?;
    let text = mail.sent::<AccessAnsweredEmail>()[0].html().expect("a page").to_owned();
    assert!(!text.contains("A new secret"), "{text}");
    assert_eq!(listed(&app, &stranger, "sent").await[0]["dataset"], Value::Null);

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
