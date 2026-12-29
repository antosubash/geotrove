//! Asking the owner of a dataset for access without an account.

mod support;

use std::num::NonZeroU32;

use app::mail::{AccessAnsweredEmail, AccessRequestedEmail, InvitationEmail};
use app::models::{AccessRequest, Dataset, Grant, GrantRole, User};
use app::services::invitations::{self, Details, Offer};
use app::settings::{self, Days, MailServer};
use laravel::feature;
use laravel::hash;
use laravel::mail::{self, MailFake};
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;
use support::asking::*;
use support::{comparable, grant, in_days, user};

const ADDRESS: &str = "guest@example.org";

/// Its owner and the dataset. An institute without a mail server could not answer a guest.
async fn open_to_guests() -> laravel::Result<(User, Dataset)> {
    let server = json!({"host": "mail.example.com", "from": "geotrove@example.com"});
    feature::activate_with(settings::mail_server, serde_json::from_value::<MailServer>(server)?).await?;
    let (_, owner, dataset) = offered().await?;

    Ok((owner, dataset))
}

async fn ask_as(app: &Application, dataset: &Dataset, email: &str) -> TestResponse {
    app.post(format!("/datasets/{}/access-requests", dataset.id))
        .form([
            ("name", "Gwen Guest"),
            ("email", email),
            ("reason", "For my secret thesis"),
        ])
        .await
}

async fn guest_page(app: &Application, dataset: &Dataset) -> Value {
    let page = app.get(format!("/datasets/{}", dataset.id)).await;
    page.assert_inertia().component("datasets/found").page().props["asking"].clone()
}

fn invitation(mail: &MailFake) -> (String, String) {
    let emails = mail.queued::<InvitationEmail>();
    let email = emails.last().expect("an invitation");
    let (_, token) = email.mailable().url.split_once("token=").expect("a link");

    (token.to_owned(), email.html().expect("a page").to_owned())
}

#[laravel::test]
async fn a_guest_asks_is_invited_and_opens_the_dataset(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, dataset) = open_to_guests().await?;
    assert_eq!(guest_page(&app, &dataset).await["state"], "guest");

    ask_as(&app, &dataset, ADDRESS)
        .await
        .assert_redirect()
        .assert_session_present("status");
    let request = only().await?;
    assert_eq!((request.user_id, request.email.as_deref()), (None, Some(ADDRESS)));
    // Only the owner gets an email before the decision.
    assert_eq!(times(&mail), (1, 0));
    assert!(mail.queued::<InvitationEmail>().is_empty());
    let told = mail.sent::<AccessRequestedEmail>()[0]
        .html()
        .expect("a page")
        .to_owned();
    assert!(
        told.contains("Gwen Guest") && told.contains("has not confirmed"),
        "{told}"
    );

    let waiting = listed(&app, &owner, "waiting").await;
    assert_eq!(waiting[0]["email"], ADDRESS);
    assert_eq!(waiting[0]["is_guest"], true);
    assert_eq!(waiting[0]["is_staff"], false);

    let until = in_days(3);
    let decision = json!({ "decision": "granted", "expires_at": until, "answer": "Welcome <b>back</b>" });
    answer(&app, &owner, request.id, decision).await.assert_redirect();
    // The invitation is the only email, and holds what the owner wrote.
    assert_eq!(times(&mail), (1, 0));
    let (token, text) = invitation(&mail);
    assert!(text.contains("Welcome &lt;b&gt;back"), "{text}");
    assert!(!text.contains("secret thesis") && !text.contains("Gwen"), "{text}");
    assert_eq!(Grant::query().count().await?, 0);

    let details = Details {
        name: "Gwen".to_owned(),
        password: hash::make("a long password for this test").await?,
    };
    let (person, found) = invitations::accept(&token, Some(details)).await?;
    assert_eq!((person.email.as_str(), found), (ADDRESS, Some(dataset.id)));
    let given = Grant::query().first_or_fail().await?;
    assert_eq!(given.role, GrantRole::Viewer);
    let second = |moment: Option<Timestamp>| moment.map(|end| end.strftime("%F %T").to_string());
    assert_eq!(second(given.expires_at), second(until));
    let page = status_for(&app, &person, &dataset).await;
    page.assert_inertia().component("datasets/show");

    Ok(())
}

/// Otherwise anyone could learn who has an account, who asked and who has access.
#[laravel::test]
async fn the_answer_says_nothing_about_an_address(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let (owner, dataset) = open_to_guests().await?;
    let (member, viewer) = (user().await?, user().await?);
    grant(&dataset, &viewer, None).await?;
    feature::deactivate(settings::guest_access_requests_per_day).await?;

    let first = comparable(&ask_as(&app, &dataset, ADDRESS).await, "no id");
    // A second one from the same address, one of an account, of someone with access, and of the owner.
    for address in [ADDRESS, &member.email, &viewer.email, &owner.email] {
        assert_eq!(
            comparable(&ask_as(&app, &dataset, address).await, "no id"),
            first,
            "{address}"
        );
    }
    // The first one stands, and capital letters make no other address.
    ask_as(&app, &dataset, "Guest@Example.org").await.assert_redirect();
    let from_guest = AccessRequest::email.eq(ADDRESS);
    assert_eq!(AccessRequest::query().filter(from_guest).count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_refusal_reaches_a_guest_once_and_repeats_nothing(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, dataset) = open_to_guests().await?;
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();
    let refusal = json!({ "decision": "refused", "answer": "Not this year" });
    let request = only().await?.id;
    answer(&app, &owner, request, refusal.clone()).await.assert_redirect();
    answer(&app, &owner, request, refusal)
        .await
        .assert_invalid(&["decision"]);

    let sent = mail.sent::<AccessAnsweredEmail>();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].has_to(ADDRESS));
    let text = sent[0].html().expect("a page");
    assert!(
        text.contains(&dataset.title) && text.contains("Not this year"),
        "{text}"
    );
    for word in ["Gwen", "secret thesis", "account page"] {
        assert!(!text.contains(word), "{word}: {text}");
    }

    // Asking again tells nobody anything before 30 days have passed.
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();
    assert_eq!(AccessRequest::query().count().await?, 1);
    app.travel(31.days());
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();
    assert_eq!(AccessRequest::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn the_limit_counts_for_a_network(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (owner, dataset) = open_to_guests().await?;
    feature::activate_with(
        settings::guest_access_requests_per_day,
        NonZeroU32::new(2).expect("two"),
    )
    .await?;
    let from = |ip: [u8; 4], email: &'static str| {
        app.post(format!("/datasets/{}/access-requests", dataset.id))
            .json(json!({ "name": "Gwen", "email": email, "reason": "Work" }))
            .with_ip(ip)
    };
    let here = [203, 0, 113, 7];
    let answers = tokio::join!(
        from(here, "a@example.org"),
        from(here, "b@example.org"),
        from(here, "c@example.org"),
        from(here, "d@example.org"),
    );
    let refused = [answers.0, answers.1, answers.2, answers.3]
        .iter()
        .filter(|answer| answer.status() == 422)
        .count();
    assert_eq!(refused, 2);
    assert_eq!(listed(&app, &owner, "waiting").await.len(), 2);
    // Also for an address that has asked already, or the limit would tell which have.
    from(here, "a@example.org").await.assert_invalid(&["reason"]);
    from([198, 51, 100, 1], "e@example.org").await.assert_redirect();

    // People with an account do not wait for guests in the same network.
    let person = user().await?;
    ask(&app, &person, &dataset).with_ip(here).await.assert_redirect();

    Ok(())
}

#[laravel::test]
async fn a_guest_gives_a_name_an_address_and_accepts_the_terms(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (_, dataset) = open_to_guests().await?;
    let send = |form: Value| app.post(format!("/datasets/{}/access-requests", dataset.id)).json(form);
    send(json!({ "reason": "Work" }))
        .await
        .assert_invalid(&["name", "email"]);
    send(json!({ "name": "Gwen", "email": "nowhere", "reason": "Work" }))
        .await
        .assert_invalid(&["email"]);

    write_terms(&dataset, "Only for research.").await?;
    assert_eq!(guest_page(&app, &dataset).await["terms"], "Only for research.");
    let mut form = json!({ "name": "Gwen", "email": ADDRESS, "reason": "Work", "terms": "Only for research." });
    send(form.clone()).await.assert_invalid(&["accepted"]);
    form["accepted"] = json!(true);
    send(form.clone()).await.assert_redirect();
    assert_eq!(only().await?.terms.as_deref(), Some("Only for research."));

    // Without a mail server nobody could be answered.
    feature::deactivate(settings::mail_server).await?;
    assert_eq!(guest_page(&app, &dataset).await["state"], "login");
    form["email"] = json!("other@example.org");
    send(form).await.assert_invalid(&["reason"]);

    Ok(())
}

#[laravel::test]
async fn the_name_and_the_address_go_and_nobody_waits_for_ever(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (owner, dataset) = open_to_guests().await?;
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();
    let person = user().await?;
    ask(&app, &person, &dataset).await.assert_redirect();
    let of_guest = || AccessRequest::query().filter(AccessRequest::user_id.is_null());
    let request = of_guest().first_or_fail().await?.id;
    answer(&app, &owner, request, json!({ "decision": "refused" }))
        .await
        .assert_redirect();

    app.travel(29.days());
    app.command("leftovers:clean").await.assert_successful();
    assert!(of_guest().first_or_fail().await?.email.is_some());
    app.travel(2.days());
    app.command("leftovers:clean").await.assert_successful();
    let old = of_guest().first_or_fail().await?;
    assert_eq!((old.name, old.email), (None, None));
    // The owner still sees what they decided.
    assert_eq!(listed(&app, &owner, "answered").await[0]["name"], Value::Null);

    // One that nobody decides ends, while people with an account go on waiting.
    ask_as(&app, &dataset, "late@example.org").await.assert_redirect();
    app.travel(89.days());
    app.command("leftovers:clean").await.assert_successful();
    assert_eq!(listed(&app, &owner, "waiting").await.len(), 2);
    app.travel(2.days());
    app.command("leftovers:clean").await.assert_successful();
    assert_eq!(listed(&app, &owner, "waiting").await.len(), 1);
    assert_eq!(listed(&app, &person, "sent").await[0]["state"], "waiting");
    app.travel(31.days());
    app.command("leftovers:clean").await.assert_successful();
    assert_eq!(of_guest().count().await?, 1);

    Ok(())
}

/// Nobody has to answer a request twice.
#[laravel::test]
async fn sharing_with_the_address_ends_the_request(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (owner, dataset) = open_to_guests().await?;
    let member = user().await?;
    ask_as(&app, &dataset, &member.email).await.assert_redirect();
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();

    app.post(format!("/datasets/{}/grants", dataset.id))
        .json(json!({ "email": member.email, "role": "viewer" }))
        .acting_as(&owner)
        .await
        .assert_redirect();
    let waiting = listed(&app, &owner, "waiting").await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0]["email"], ADDRESS);

    Ok(())
}

/// The form of a guest says nothing about what the address has already, so the owner may not think of it.
#[laravel::test]
async fn granting_takes_nothing_away_from_the_address(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, dataset) = open_to_guests().await?;
    let (editor, viewer) = (user().await?, user().await?);
    let offer = |until| Offer {
        dataset: &dataset,
        owner: &owner,
        role: GrantRole::Editor,
        access_until: until,
    };
    Grant::give(dataset.id, editor.id, GrantRole::Editor, None).await?;
    Grant::give(dataset.id, viewer.id, GrantRole::Viewer, in_days(9)).await?;
    invitations::invite(ADDRESS, Some(offer(in_days(20)))).await?;

    let day = |end: Option<Timestamp>| end.map(|end| end.strftime("%F").to_string());
    for (address, role, until) in [
        (editor.email.as_str(), GrantRole::Editor, None),
        (&viewer.email, GrantRole::Viewer, in_days(9)),
        (ADDRESS, GrantRole::Editor, in_days(20)),
    ] {
        ask_as(&app, &dataset, address).await.assert_redirect();
        let request = AccessRequest::query()
            .filter(AccessRequest::email.eq(address))
            .first_or_fail()
            .await?;
        let decision = json!({ "decision": "granted", "expires_at": in_days(3) });
        answer(&app, &owner, request.id, decision).await.assert_redirect();

        let details = (address == ADDRESS).then_some(Details {
            name: "Gwen".to_owned(),
            password: hash::make("a long password for this test").await?,
        });
        let (person, _) = invitations::accept(&invitation(&mail).0, details).await?;
        let given = Grant::query()
            .filter(Grant::user_id.eq(person.id))
            .first_or_fail()
            .await?;
        assert_eq!((given.role, day(given.expires_at)), (role, day(until)), "{address}");
    }

    Ok(())
}

#[laravel::test]
async fn an_answer_in_another_way_ends_the_request(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let (owner, dataset) = open_to_guests().await?;
    let member = user().await?;
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();
    ask_as(&app, &dataset, &member.email).await.assert_redirect();
    ask(&app, &member, &dataset).await.assert_redirect();

    let offer = Offer {
        dataset: &dataset,
        owner: &owner,
        role: GrantRole::Viewer,
        access_until: None,
    };
    invitations::invite(ADDRESS, Some(offer)).await?;
    assert_eq!(listed(&app, &owner, "waiting").await.len(), 2);

    let with_account = AccessRequest::query()
        .filter(AccessRequest::user_id.eq(member.id))
        .first_or_fail()
        .await?;
    answer(&app, &owner, with_account.id, json!({ "decision": "granted" }))
        .await
        .assert_redirect();
    assert!(listed(&app, &owner, "waiting").await.is_empty());
    assert_eq!(listed(&app, &member, "sent").await[0]["state"], "granted");

    Ok(())
}

/// Or a refused address could ask again before the day that the page names.
#[laravel::test]
async fn a_refused_address_stays_for_the_days_that_it_has_to_wait(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (owner, dataset) = open_to_guests().await?;
    feature::activate_with(settings::leftovers_days, serde_json::from_value::<Days>(json!(5))?).await?;
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();
    let request = only().await?.id;
    answer(&app, &owner, request, json!({ "decision": "refused" }))
        .await
        .assert_redirect();
    app.travel(29.days());
    app.command("leftovers:clean").await.assert_successful();
    ask_as(&app, &dataset, ADDRESS).await.assert_redirect();
    assert_eq!(only().await?.email.as_deref(), Some(ADDRESS));

    Ok(())
}
