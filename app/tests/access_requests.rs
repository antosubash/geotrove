//! Asking the owner of a dataset for access, and what the owner answers.

mod support;

use std::num::NonZeroU32;

use app::mail::{AccessAnsweredEmail, AccessRequestedEmail, DatasetSharedEmail};
use app::models::{AccessDecision, AccessRequest, Dataset, Grant, GrantRole};
use app::policies::Visitor;
use app::services::access_requests;
use app::settings;
use laravel::feature;
use laravel::mail;
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::levels::offer_to_find;
use support::{administrator, comparable, dataset_of, grant, in_days, user};

use support::asking::*;

const TERMS: &str = "Only for research.\nDo not pass it on.";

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

    // Without a mail server, guests cannot ask, nor can someone whose address nobody has confirmed.
    let form = json!({ "reason": "For my thesis", "name": "Gwen", "email": "gwen@example.org" });
    app.post(format!("/datasets/{}/access-requests", dataset.id))
        .json(form.clone())
        .await
        .assert_invalid(&["reason"]);
    let mut unverified = user().await?;
    update!(unverified {
        email_verified_at: None::<laravel::time::Timestamp>
    })
    .await?;
    ask_with(&app, &unverified, &dataset, form)
        .await
        .assert_invalid(&["reason"]);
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

/// Whoever answers the last request of a page would read that none waits.
#[laravel::test]
async fn a_page_past_the_end_leads_to_the_last_one(app: Application) -> laravel::Result<()> {
    let (_, owner, dataset) = offered().await?;
    for _ in 0..21 {
        support::ask_for(&dataset, &user().await?).await?;
    }
    let get = |page: u64| {
        app.get(format!("/access-requests?view=waiting&page={page}"))
            .acting_as(&owner)
    };
    let second = get(2).await;
    let props = second.assert_inertia().page().props.clone();
    assert_eq!(props["requests"]["data"].as_array().map(Vec::len), Some(1));
    let last = props["requests"]["data"][0]["id"].as_str().expect("an id").parse()?;
    answer(&app, &owner, last, json!({ "decision": "refused" }))
        .await
        .assert_redirect();

    let past = get(2).await;
    let to = past
        .assert_redirect()
        .header("location")
        .expect("an address")
        .to_owned();
    assert!(to.contains("view=waiting") && to.contains("page=1"), "{to}");

    // Who answers it once more there still reads why that failed.
    let again = app
        .post(format!("/access-requests/{last}/decision"))
        .form([("decision", "granted")])
        .from("/access-requests?view=waiting&page=2")
        .follow_redirects()
        .acting_as(&owner)
        .await;
    let props = again.assert_inertia().page().props.clone();
    assert_eq!(props["requests"]["data"].as_array().map(Vec::len), Some(20));
    assert!(props["errors"]["decision"].is_string(), "{}", props["errors"]);
    assert!(listed(&app, &owner, "sent").await.is_empty());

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
