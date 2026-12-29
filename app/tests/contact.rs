//! A message from someone who sees a dataset to its owner, without telling them the owner's address.

mod support;

use std::num::NonZeroU32;

use app::mail::ContactEmail;
use app::models::{AgreedAccess, Dataset, DatasetKind, User};
use app::settings;
use laravel::feature;
use laravel::mail::{self, MailFake};
use laravel::model::update;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::{People, people, user};

fn write(app: &Application, person: &User, dataset: &Dataset, message: &str) -> TestRequest {
    app.post(format!("/datasets/{}/messages", dataset.id))
        .form([("message", message)])
        .acting_as(person)
}

async fn props(app: &Application, person: &User, dataset: &Dataset) -> Value {
    let page = app.get(format!("/datasets/{}", dataset.id)).acting_as(person).await;
    Value::Object(page.assert_inertia().page().props.clone())
}

fn assert_nothing_to(mail: &MailFake) {
    mail.assert_queued_times::<ContactEmail>(0);
}

#[laravel::test]
async fn the_owner_gets_the_message_and_can_answer_it(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let mail = mail::fake();

    let page = props(&app, colleague, dataset).await;
    assert_eq!(page["viewer"]["can_contact"], true);
    assert!(!page.to_string().contains(&owner.email));
    assert_eq!(props(&app, owner, dataset).await["viewer"]["can_contact"], false);

    write(&app, colleague, dataset, "Which year is this?\nThank you")
        .await
        .assert_status(302);

    mail.assert_queued_to::<ContactEmail>(owner.email.as_str());
    let queued = mail.queued::<ContactEmail>();
    let sent = queued.last().expect("a message").mailable();
    assert_eq!(sent.lines, ["Which year is this?", "Thank you"]);
    assert_eq!((&sent.name, &sent.reply_to), (&colleague.name, &colleague.email));
    assert!(sent.url.ends_with(&format!("/datasets/{}", dataset.id)));
    Ok(())
}

#[laravel::test]
async fn nobody_writes_without_seeing_the_dataset_or_as_its_own_owner(app: Application) -> laravel::Result<()> {
    let People { dataset, owner, .. } = &people().await?;
    let stranger = &user().await?;
    let mail = mail::fake();

    write(&app, stranger, dataset, "Hello").await.assert_not_found();
    write(&app, owner, dataset, "Hello").await.assert_status(302);

    assert_nothing_to(&mail);
    Ok(())
}

#[laravel::test]
async fn an_empty_or_endless_message_is_refused(app: Application) -> laravel::Result<()> {
    let People { dataset, colleague, .. } = &people().await?;
    let mail = mail::fake();

    write(&app, colleague, dataset, "").await.assert_invalid(&["message"]);
    write(&app, colleague, dataset, &"a".repeat(2001))
        .await
        .assert_invalid(&["message"]);

    assert_nothing_to(&mail);
    Ok(())
}

#[laravel::test]
async fn a_person_sends_only_so_many_a_day(app: Application) -> laravel::Result<()> {
    let People { dataset, colleague, .. } = &people().await?;
    feature::activate_with(settings::messages_per_day, NonZeroU32::new(2).expect("not zero")).await?;
    let mail = mail::fake();

    for _ in 0..2 {
        write(&app, colleague, dataset, "Hello").await.assert_status(302);
    }
    write(&app, colleague, dataset, "Hello")
        .await
        .assert_invalid(&["message"]);

    mail.assert_queued_times::<ContactEmail>(2);
    Ok(())
}

#[laravel::test]
async fn an_owner_whose_account_is_closed_to_them_gets_nothing(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let mut owner = owner.clone();
    update!(owner {
        disabled_at: laravel::now()
    })
    .await?;
    let mail = mail::fake();

    assert_eq!(props(&app, colleague, dataset).await["viewer"]["can_contact"], false);
    write(&app, colleague, dataset, "Hello")
        .await
        .assert_invalid(&["message"]);

    assert_nothing_to(&mail);
    Ok(())
}

#[laravel::test]
async fn a_title_with_a_line_break_still_makes_a_subject(app: Application) -> laravel::Result<()> {
    let People { dataset, colleague, .. } = &people().await?;
    let mut dataset = dataset.clone();
    update!(dataset {
        title: "Snow\r\nBcc: someone".to_owned()
    })
    .await?;
    let mail = mail::fake();

    write(&app, colleague, &dataset, "Hello").await.assert_status(302);

    let queued = mail.queued::<ContactEmail>();
    assert_eq!(queued.last().expect("a message").mailable().title, "Snow  Bcc: someone");
    Ok(())
}

#[laravel::test]
async fn a_guest_who_sees_a_public_dataset_sends_nothing(app: Application) -> laravel::Result<()> {
    let people = &people().await?;
    let dataset = &people.dataset;
    support::levels::open(people, Some(AgreedAccess::Public), None).await?;
    let mail = mail::fake();

    app.post(format!("/datasets/{}/messages", dataset.id))
        .form([("message", "Hello")])
        .await
        .assert_status(302);

    assert_nothing_to(&mail);
    Ok(())
}

#[laravel::test]
async fn a_message_about_a_collection_calls_it_one(app: Application) -> laravel::Result<()> {
    let People { dataset, colleague, .. } = &people().await?;
    let mail = mail::fake();
    let mut collection = dataset.clone();
    update!(collection {
        kind: DatasetKind::Images
    })
    .await?;

    write(&app, colleague, dataset, "Hello").await.assert_status(302);

    let queued = &mail.queued::<ContactEmail>()[0];
    let text = queued.html().expect("a page");
    assert!(text.contains("Open the collection"), "{text}");

    Ok(())
}
