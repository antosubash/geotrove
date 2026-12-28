//! Emails about shared datasets and finished files. That conversions send them is tested in `convert_version.rs`.

mod support;

use app::http::handlers::datasets;
use app::jobs::{TellAboutFile, TellAboutShare};
use app::mail::{DatasetSharedEmail, FileFailedEmail, FileReadyEmail};
use app::models::{Dataset, DatasetKind, DatasetVersion, Grant, GrantRole, Status, User};
use laravel::mail::{self, MailFake};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;
use support::{dataset_of, grant, in_days, user, version_of};

async fn share(app: &Application, dataset: &Dataset, owner: &User, with: &User, role: &str) -> TestResponse {
    app.post(format!("/datasets/{}/grants", dataset.id))
        .form([("email", with.email.as_str()), ("role", role)])
        .acting_as(owner)
        .await
}

/// What a job does that has waited in the queue until now.
async fn send_share(dataset: &Dataset, person: &User) -> laravel::Result<()> {
    let (dataset_id, user_id) = (dataset.id, person.id);
    TellAboutShare { dataset_id, user_id }.dispatch_sync().await?;
    Ok(())
}

async fn send_file(version: &DatasetVersion) -> laravel::Result<()> {
    TellAboutFile { version_id: version.id }.dispatch_sync().await?;
    Ok(())
}

async fn turn_off(app: &Application, person: &User) {
    app.put("/account/emails")
        .acting_as(person)
        .json(json!({ "wanted": false }))
        .await
        .assert_redirect();
}

fn html(mail: &MailFake) -> String {
    mail.sent::<DatasetSharedEmail>()[0].html().expect("a page").to_owned()
}

#[laravel::test]
async fn someone_learns_once_that_a_dataset_is_shared_with_them(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;

    share(&app, &dataset, &owner, &colleague, "viewer")
        .await
        .assert_redirect();
    mail.assert_sent_to::<DatasetSharedEmail>(&colleague);
    let text = html(&mail);
    assert!(text.contains(&owner.email) && text.contains("You can see it"), "{text}");
    assert!(text.contains(&route!(datasets::show, dataset.id)?), "{text}");

    // Another role is no news.
    share(&app, &dataset, &owner, &colleague, "editor")
        .await
        .assert_redirect();
    mail.assert_sent_times::<DatasetSharedEmail>(1);

    Ok(())
}

#[laravel::test]
async fn an_end_that_has_passed_makes_sharing_news_again(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    grant(&dataset, &colleague, in_days(-1)).await?;

    share(&app, &dataset, &owner, &colleague, "editor")
        .await
        .assert_redirect();
    mail.assert_sent_times::<DatasetSharedEmail>(1);
    assert!(html(&mail).contains("You can edit it"));

    Ok(())
}

/// The email names the dataset, so whoever may no longer see it gets none.
#[laravel::test]
async fn nothing_is_sent_when_access_ended_while_it_waited(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, colleague) = (user().await?, user().await?);
    let mut dataset = dataset_of(&owner).await?;
    {
        let queue = queue::fake();
        share(&app, &dataset, &owner, &colleague, "viewer")
            .await
            .assert_redirect();
        queue.assert_pushed::<TellAboutShare>();
    }
    mail.assert_nothing_sent();

    Grant::query().delete().await?;
    send_share(&dataset, &colleague).await?;
    // Still nothing when everyone may see it: nobody shares it with them any more.
    update!(dataset {
        agreed_access: app::models::AgreedAccess::Public
    })
    .await?;
    send_share(&dataset, &colleague).await?;

    grant(&dataset, &colleague, in_days(-1)).await?;
    send_share(&dataset, &colleague).await?;
    Grant::query().delete().await?;

    Grant::give(dataset.id, colleague.id, GrantRole::Viewer, None).await?;
    let mut disabled = colleague.clone();
    update!(disabled {
        disabled_at: Some(laravel::now())
    })
    .await?;
    send_share(&dataset, &colleague).await?;
    mail.assert_nothing_sent();

    // Neither a deleted dataset nor a closed account is an error.
    let dataset_id = dataset.id;
    Dataset::query().filter(Dataset::id.eq(dataset_id)).delete().await?;
    TellAboutShare {
        dataset_id,
        user_id: colleague.id,
    }
    .dispatch_sync()
    .await?;
    TellAboutShare { dataset_id, user_id: 0 }.dispatch_sync().await?;
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn whoever_turned_them_off_gets_none(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let version = version_of(&dataset).await?;
    turn_off(&app, &owner).await;
    turn_off(&app, &colleague).await;
    app.get("/account")
        .acting_as(&User::find_or_fail(colleague.id).await?)
        .await
        .assert_inertia()
        .equals("wants_emails", false);

    share(&app, &dataset, &owner, &colleague, "viewer")
        .await
        .assert_redirect();
    send_file(&version).await?;
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn only_the_owner_learns_how_a_file_ended(_app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, editor) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    Grant::give(dataset.id, editor.id, GrantRole::Editor, None).await?;
    let mut version = version_of(&dataset).await?;

    for status in [Status::Uploading, Status::Importing, Status::Converting] {
        update!(version { status: status }).await?;
        send_file(&version).await?;
    }
    mail.assert_nothing_sent();

    update!(version {
        status: Status::Ready,
        released_at: None::<laravel::time::Timestamp>,
    })
    .await?;
    send_file(&version).await?;
    update!(version {
        released_at: Some(laravel::now())
    })
    .await?;
    send_file(&version).await?;
    let ready = mail.sent::<FileReadyEmail>();
    let waits: Vec<_> = ready.iter().map(|email| email.mailable().waits_for_release).collect();
    assert_eq!(waits, [true, false]);
    assert!(ready.iter().all(|email| email.has_to(&owner.email)));

    update!(version {
        status: Status::Failed,
        failure_reason: Some("This file has no <b>coordinate system</b>".to_owned()),
    })
    .await?;
    send_file(&version).await?;
    let failed = &mail.sent::<FileFailedEmail>()[0];
    let text = failed.html().expect("a page");
    assert!(failed.has_to(&owner.email) && !failed.mailable().is_import);
    assert!(text.contains("This file has no &lt;b&gt;coordinate"), "{text}");

    Ok(())
}

#[laravel::test]
async fn an_email_to_someone_who_reads_german_is_german(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = user().await?;
    let colleague = create!(User::factory() { locale: Some("de".to_owned()) }).await?;
    let dataset = dataset_of(&owner).await?;

    // The owner reads English, so the language is that of the reader.
    share(&app, &dataset, &owner, &colleague, "viewer")
        .await
        .assert_redirect();

    let sent = mail.sent::<DatasetSharedEmail>();
    assert_eq!(sent[0].subject(), "Ein Datensatz wurde mit Ihnen geteilt");
    let text = html(&mail);
    assert!(text.contains("Sie können ihn ansehen"), "{text}");
    assert!(!text.contains("You can see it"), "{text}");

    Ok(())
}

#[laravel::test]
async fn emails_about_a_collection_call_it_a_collection(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = user().await?;
    let colleague = create!(User::factory() { locale: Some("de".to_owned()) }).await?;
    let mut dataset = dataset_of(&owner).await?;
    update!(dataset {
        kind: DatasetKind::Images
    })
    .await?;

    share(&app, &dataset, &owner, &colleague, "viewer")
        .await
        .assert_redirect();
    let shared = &mail.sent::<DatasetSharedEmail>()[0];
    assert_eq!(shared.subject(), "Eine Sammlung wurde mit Ihnen geteilt");
    let text = shared.html().expect("a page");
    assert!(
        text.contains("Sie können sie ansehen") && text.contains("Sammlung öffnen"),
        "{text}"
    );

    let mut version = version_of(&dataset).await?;
    update!(version { status: Status::Ready }).await?;
    send_file(&version).await?;
    let ready = &mail.sent::<FileReadyEmail>()[0];
    assert_eq!(ready.subject(), "A file in your collection is ready");
    let text = ready.html().expect("a page");
    assert!(!text.contains(" dataset"), "{text}");

    update!(version { status: Status::Failed }).await?;
    send_file(&version).await?;
    let failed = &mail.sent::<FileFailedEmail>()[0];
    assert_eq!(failed.subject(), "A file in your collection could not be used");
    let text = failed.html().expect("a page");
    assert!(!text.contains(" dataset"), "{text}");

    Ok(())
}
