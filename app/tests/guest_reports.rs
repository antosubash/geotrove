//! Reports about photos by people without an account.

mod support;

use std::num::NonZeroU32;

use app::jobs::TellReporter;
use app::mail::ReportOutcomeEmail;
use app::models::{AgreedAccess, Image, ImageReport, ImageState, Verdict};
use app::services::language::Language;
use app::settings::{self, HelpContact, MailServer};
use laravel::feature;
use laravel::mail;
use laravel::model::update;
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::levels::open;
use support::photos::{PLACE, archive_of, cover, photo};
use support::{People, administrator, people};

const ADDRESS: &str = "guest@example.org";

/// A photo that everyone may see.
async fn public_photo(people: &People) -> laravel::Result<Image> {
    let version = archive_of(&people.dataset).await?;
    let mut image = cover(photo(&version, "secret.jpg", Some(PLACE)).await?, &json!([])).await?;
    update!(image {
        state: ImageState::Checked
    })
    .await?;
    open(people, Some(AgreedAccess::Public), None).await?;

    Ok(image)
}

/// Without one, nobody is asked for an address.
async fn set_up_email() -> laravel::Result<()> {
    let server = json!({"host": "mail.example.com", "from": "geotrove@example.com"});
    feature::activate_with(settings::mail_server, serde_json::from_value::<MailServer>(server)?).await
}

async fn report(app: &Application, image: &Image, form: Value) -> TestResponse {
    app.post(format!("/images/{}/reports", image.id)).json(form).await
}

async fn only_report() -> laravel::Result<ImageReport> {
    let mut reports = ImageReport::all().await?;
    assert_eq!(reports.len(), 1);
    Ok(reports.remove(0))
}

async fn props(app: &Application, address: &str, person: Option<&app::models::User>) -> String {
    let request = app
        .get(address)
        .header("x-inertia", "true")
        .header("accept", "application/json");
    let answer = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };
    answer.assert_ok().json()["props"].to_string()
}

#[laravel::test]
async fn a_guest_hides_a_photo_and_learns_what_became_of_it(app: Application) -> laravel::Result<()> {
    set_up_email().await?;
    let queue = queue::fake();
    let people = people().await?;
    let image = public_photo(&people).await?;
    let small = format!("/images/{}/small", image.id);
    app.get(&small).await.assert_ok();

    let form = json!({"reason": "private", "note": "My garden", "email": ADDRESS});
    app.post(format!("/images/{}/reports", image.id))
        .cookie("language", "de")
        .json(form)
        .await
        .assert_redirect();
    app.get(&small).await.assert_not_found();
    let reported = only_report().await?;
    assert_eq!((reported.user_id, reported.hides), (None, true));
    assert_eq!(reported.email.as_deref(), Some(ADDRESS));

    // Whoever decides reads the report, but not who sent it.
    for (address, person) in [
        ("/reports", &people.owner),
        ("/reports", &people.editor),
        ("/admin/reports", &administrator().await?),
    ] {
        let props = props(&app, address, Some(person)).await;
        assert!(props.contains("My garden"), "{props}");
        assert!(!props.contains(ADDRESS), "{props}");
    }

    app.post(format!("/reports/{}/decision", reported.id))
        .json(json!({"decision": "keep", "run": image.current_run_id}))
        .acting_as(&people.owner)
        .await
        .assert_redirect();
    let ended = only_report().await?;
    assert_eq!(
        (ended.email, ended.language, ended.decision),
        (None, None, Some(Verdict::Keep))
    );
    queue.assert_pushed_where::<TellReporter>(|job| {
        job.email == ADDRESS && job.language == Language::De && job.verdict == Verdict::Keep
    });
    Ok(())
}

#[laravel::test]
async fn deleting_the_photo_tells_them_too(app: Application) -> laravel::Result<()> {
    set_up_email().await?;
    let queue = queue::fake();
    let people = people().await?;
    let image = public_photo(&people).await?;
    report(&app, &image, json!({"reason": "rights", "email": ADDRESS})).await;
    // This one left no address.
    report(&app, &image, json!({"reason": "rights"})).await;
    app.delete(format!("/images/{}", image.id))
        .acting_as(&people.owner)
        .await
        .assert_no_content();

    let ended = ImageReport::all().await?;
    assert_eq!(ended.len(), 2);
    assert!(ended.iter().all(|report| report.email.is_none()));
    queue.assert_pushed_times::<TellReporter>(1);
    queue.assert_pushed_where::<TellReporter>(|job| job.verdict == Verdict::Deleted);
    Ok(())
}

/// The title of a collection that is no longer public is not for them.
#[laravel::test]
async fn the_email_names_only_what_everyone_may_see(_app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let people = people().await?;
    public_photo(&people).await?;
    let tell = async || {
        TellReporter {
            email: ADDRESS.to_owned(),
            language: Language::De,
            dataset_id: people.dataset.id,
            verdict: Verdict::Withhold,
        }
        .handle()
        .await
    };
    tell().await?;
    open(&people, None, None).await?;
    tell().await?;

    let titles: Vec<_> = mail
        .sent::<ReportOutcomeEmail>()
        .iter()
        .map(|sent| sent.mailable().title.clone())
        .collect();
    assert_eq!(titles, [Some(people.dataset.title.clone()), None]);
    mail.assert_sent_to::<ReportOutcomeEmail>(ADDRESS);
    Ok(())
}

#[laravel::test]
async fn the_email_says_what_was_decided(_app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let people = people().await?;
    for (verdict, said) in [
        (Verdict::Keep, "nichts beanstandet"),
        (Verdict::Withhold, "vor anderen verborgen"),
        (Verdict::Corrected, "Es wurde korrigiert"),
        (Verdict::Deleted, "Das Foto wurde gelöscht"),
    ] {
        TellReporter {
            email: ADDRESS.to_owned(),
            language: Language::De,
            dataset_id: people.dataset.id,
            verdict,
        }
        .handle()
        .await?;
        let sent = mail.sent::<ReportOutcomeEmail>();
        let text = sent.last().and_then(|sent| sent.html()).expect("a page");
        assert!(text.contains(said), "{verdict:?}: {text}");
    }
    Ok(())
}

/// Someone with an account finds the outcome on a page, so no address is stored a second time.
#[laravel::test]
async fn only_guests_leave_an_address(app: Application) -> laravel::Result<()> {
    set_up_email().await?;
    let people = people().await?;
    let image = public_photo(&people).await?;
    report(&app, &image, json!({"reason": "mistake", "email": "nonsense"}))
        .await
        .assert_invalid(&["email"]);

    app.post(format!("/images/{}/reports", image.id))
        .json(json!({"reason": "mistake", "email": ADDRESS}))
        .acting_as(&people.colleague)
        .await
        .assert_redirect();
    let stored = only_report().await?;
    assert_eq!((stored.email, stored.user_id), (None, Some(people.colleague.id)));

    // Without a confirmed address, nobody has such a page.
    app.post(format!("/images/{}/reports", image.id))
        .json(json!({"reason": "rights", "email": ADDRESS}))
        .acting_as(people.named("unverified account"))
        .await
        .assert_redirect();
    let as_guest = ImageReport::query().filter(ImageReport::user_id.is_null());
    assert_eq!(as_guest.first_or_fail().await?.email.as_deref(), Some(ADDRESS));

    // Nobody would get an answer.
    feature::deactivate(settings::mail_server).await?;
    report(&app, &image, json!({"reason": "offensive", "email": ADDRESS})).await;
    let unanswered = ImageReport::hides.eq(true) & ImageReport::email.is_null();
    assert!(ImageReport::query().filter(unanswered).exists().await?);
    Ok(())
}

#[laravel::test]
async fn guests_have_a_limit_of_their_own(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = public_photo(&people).await?;
    feature::activate_with(settings::guest_reports_per_day, NonZeroU32::new(2).expect("two")).await?;
    for _ in 0..2 {
        report(&app, &image, json!({"reason": "mistake"}))
            .await
            .assert_redirect();
    }
    report(&app, &image, json!({"reason": "private"}))
        .await
        .assert_invalid(&["reason"]);
    app.get(format!("/images/{}/small", image.id)).await.assert_ok();

    // People with an account do not wait for guests in the same network.
    app.post(format!("/images/{}/reports", image.id))
        .json(json!({"reason": "mistake"}))
        .acting_as(&people.colleague)
        .await
        .assert_redirect();
    assert_eq!(ImageReport::query().count().await?, 3);
    Ok(())
}

#[laravel::test]
async fn the_form_says_whom_else_to_ask(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    public_photo(&people).await?;
    let page = format!("/datasets/{}", people.dataset.id);
    let form = async |person| -> Value {
        let props: Value = serde_json::from_str(&props(&app, &page, person).await).expect("props");
        props["report_form"].clone()
    };
    assert_eq!(
        form(None).await,
        json!({"as_guest": true, "asks_email": false, "contact": null})
    );
    set_up_email().await?;

    let contact = HelpContact::try_from("Write to data@example.org.".to_owned()).expect("a contact");
    feature::activate_with(settings::help_contact, contact).await?;
    let contact = "Write to data@example.org.";
    assert_eq!(
        form(None).await,
        json!({"as_guest": true, "asks_email": true, "contact": contact})
    );
    assert_eq!(
        form(Some(&people.colleague)).await,
        json!({"as_guest": false, "asks_email": false, "contact": contact})
    );
    // Those who check the photos have other ways.
    assert_eq!(form(Some(&people.owner)).await, Value::Null);
    Ok(())
}
