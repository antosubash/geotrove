//! Reports about photos: who sends them, what they hide, and who decides about them.

mod support;

use std::num::NonZeroU32;

use app::jobs::{TellAboutReport, TellAboutWaitingReports};
use app::mail::{PhotoReportedEmail, ReportsWaitEmail};
use app::models::{
    AccessLog, Action, AgreedAccess, Deed, Grant, Image, ImageReport, ImageSize, ImageState, User, Verdict,
};
use app::settings::{self, MailServer};
use laravel::db;
use laravel::feature;
use laravel::mail;
use laravel::model::update;
use laravel::queue;
use laravel::storage;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::levels::open;
use support::photos::{PLACE, archive_of, cover, photo};
use support::{People, administrator, dataset_of, people, user};

/// A checked photo of the dataset of these people.
async fn checked_photo(people: &People) -> laravel::Result<Image> {
    let version = archive_of(&people.dataset).await?;
    let mut image = cover(photo(&version, "secret.jpg", Some(PLACE)).await?, &json!([])).await?;
    update!(image {
        state: ImageState::Checked
    })
    .await?;

    Ok(image)
}

async fn report(app: &Application, image: &Image, person: &User, reason: &str) -> TestResponse {
    app.post(format!("/images/{}/reports", image.id))
        .json(json!({"reason": reason, "note": "Behind the tree"}))
        .acting_as(person)
        .await
}

async fn decide(app: &Application, report: &ImageReport, person: &User, decision: &str) -> TestResponse {
    let image = Image::find(report.image_id.expect("a photo")).await;
    let run = image.expect("a query").and_then(|image| image.current_run_id);
    decide_about(app, report, person, decision, run).await
}

async fn decide_about(
    app: &Application,
    report: &ImageReport,
    person: &User,
    decision: &str,
    run: Option<Uuid>,
) -> TestResponse {
    app.post(format!("/reports/{}/decision", report.id))
        .json(json!({ "decision": decision, "run": run }))
        .acting_as(person)
        .await
}

async fn sees(app: &Application, image: &Image, person: Option<&User>) -> bool {
    let mut answers = Vec::new();
    for size in ["small", "full"] {
        let request = app.get(format!("/images/{}/{size}", image.id));
        let answer = match person {
            Some(person) => request.acting_as(person).await,
            None => request.await,
        };
        answers.push(answer.status() == 200);
    }
    let map = app.get(format!("/datasets/{}/images.geojson", image.dataset_id));
    let map = match person {
        Some(person) => map.acting_as(person).await,
        None => map.await,
    };
    answers.push(map.assert_ok().text().contains(&image.id.to_string()));
    answers.dedup();
    assert_eq!(answers.len(), 1, "the photo, its thumbnail and the map agree");

    answers[0]
}

/// The newest first.
async fn reports() -> laravel::Result<Vec<ImageReport>> {
    ImageReport::query()
        .order_by(ImageReport::created_at.desc())
        .order_by(ImageReport::id.desc())
        .get()
        .await
}

async fn page(app: &Application, person: &User) -> Value {
    page_at(app, "/reports", person).await
}

async fn page_at(app: &Application, address: &str, person: &User) -> Value {
    let page = app
        .get(address)
        .header("x-inertia", "true")
        .header("accept", "application/json")
        .acting_as(person)
        .await;

    page.assert_ok().json()["props"].clone()
}

#[laravel::test]
async fn what_is_private_is_hidden_until_someone_decides(app: Application) -> laravel::Result<()> {
    for (reason, hides) in [
        ("private", true),
        ("offensive", true),
        ("rights", false),
        ("mistake", false),
    ] {
        let people = people().await?;
        let image = checked_photo(&people).await?;
        open(&people, Some(AgreedAccess::Public), None).await?;
        assert!(sees(&app, &image, None).await);

        report(&app, &image, &people.colleague, reason).await.assert_redirect();

        assert_eq!(sees(&app, &image, None).await, !hides, "{reason}");
        assert_eq!(sees(&app, &image, Some(&people.colleague)).await, !hides, "{reason}");
        for checker in [&people.owner, &people.editor] {
            assert!(sees(&app, &image, Some(checker)).await, "{reason}");
        }

        decide(&app, &reports().await?[0], &people.editor, "keep")
            .await
            .assert_redirect();
        assert!(sees(&app, &image, None).await, "{reason}");
    }
    Ok(())
}

#[laravel::test]
async fn a_photo_stays_hidden_until_every_such_report_is_decided(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "offensive").await;
    // Someone who still sees it: the editor, who can report it too.
    report(&app, &image, &people.editor, "private").await;

    let [second, first] = <[ImageReport; 2]>::try_from(reports().await?).expect("two reports");
    decide(&app, &first, &people.owner, "keep").await;
    assert!(!sees(&app, &image, Some(&people.colleague)).await);
    decide(&app, &second, &people.owner, "corrected").await;
    assert!(sees(&app, &image, Some(&people.colleague)).await);
    Ok(())
}

#[laravel::test]
async fn deciding_withholds_but_never_ends_that(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "mistake").await;
    report(&app, &image, &people.colleague, "private").await;
    let [private, mistake] = <[ImageReport; 2]>::try_from(reports().await?).expect("two reports");

    decide(&app, &private, &people.editor, "withhold")
        .await
        .assert_redirect();
    let written = AccessLog::query().filter(AccessLog::action.eq(Action::Withhold));
    assert_eq!(written.count().await?, 1);
    decide(&app, &mistake, &people.editor, "keep").await.assert_redirect();

    assert!(Image::find_or_fail(image.id).await?.withheld_at.is_some());
    assert!(!sees(&app, &image, Some(&people.colleague)).await);
    let decided = ImageReport::find_or_fail(private.id).await?;
    assert_eq!(
        (decided.decision, decided.decided_by),
        (Some(Verdict::Withhold), Some(people.editor.id))
    );
    // Nobody decides twice, and a late decision changes nothing.
    decide(&app, &private, &people.owner, "keep").await.assert_status(409);
    let decided = ImageReport::find_or_fail(private.id).await?;
    assert_eq!(decided.decision, Some(Verdict::Withhold));
    Ok(())
}

/// Otherwise anyone could take a photo away again and again. Something that was covered anew has to be looked at anew.
#[laravel::test]
async fn a_photo_that_was_kept_is_not_hidden_again(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "private").await;
    app.travel(1.minutes());
    decide(&app, &reports().await?[0], &people.owner, "keep").await;

    app.travel(1.minutes());
    // The person is not told that it is hidden.
    report(&app, &image, &people.colleague, "private")
        .await
        .assert_session_has("status", "The people who check this collection will look at it.");
    assert!(sees(&app, &image, Some(&people.colleague)).await);
    assert_eq!(page(&app, &people.owner).await["waiting"], 1);

    // Not by itself either, once the photo is covered anew: the open one was about the copy before.
    app.travel(1.minutes());
    cover_again(&image).await?;
    assert!(sees(&app, &image, Some(&people.colleague)).await);
    report(&app, &image, &people.colleague, "private")
        .await
        .assert_session_has("status", "Others do not see the photo until someone has looked at it.");
    assert!(!sees(&app, &image, Some(&people.colleague)).await);
    report(&app, &image, &people.editor, "private").await.assert_redirect();
    Ok(())
}

/// Gives the photo a new copy, which someone has checked.
async fn cover_again(image: &Image) -> laravel::Result<()> {
    let (id, run) = (image.id, laravel::str::uuid7());
    db::query!("INSERT INTO image_runs (id, image_id, models, areas, unsure, created_at) VALUES ({run}, {id}, '[]', '[]', '[]', now())")
        .insert()
        .await?;
    for size in ImageSize::ALL {
        let key = Image::copy_key(image.version_id, id, run, size);
        storage::disk("s3")?.put(&key, size.file_name()).await?;
    }
    db::query!("UPDATE images SET current_run_id = {run}, state = 'checked' WHERE id = {id}")
        .update()
        .await?;

    Ok(())
}

#[laravel::test]
async fn nobody_keeps_a_copy_that_they_have_not_seen(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "private").await;
    let reported = &reports().await?[0];
    cover_again(&image).await?;

    for decision in ["keep", "corrected"] {
        for run in [image.current_run_id, None] {
            decide_about(&app, reported, &people.editor, decision, run)
                .await
                .assert_status(409);
        }
    }
    assert!(!sees(&app, &image, Some(&people.colleague)).await);
    decide(&app, reported, &people.editor, "keep").await.assert_redirect();
    assert!(sees(&app, &image, Some(&people.colleague)).await);
    Ok(())
}

#[laravel::test]
async fn only_someone_who_sees_a_photo_reports_it(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let mut image = checked_photo(&people).await?;
    let stranger = user().await?;
    report(&app, &image, &stranger, "private").await.assert_not_found();
    // Whatever is wrong with the form.
    report(&app, &image, &stranger, "nonsense").await.assert_not_found();
    report(&app, &image, &people.colleague, "nonsense")
        .await
        .assert_invalid(&["reason"]);

    // A guest gets the answer of everyone who sees it, and nothing is stored.
    open(&people, Some(AgreedAccess::Public), None).await?;
    app.post(format!("/images/{}/reports", image.id))
        .json(json!({"reason": "private"}))
        .await
        .assert_redirect();
    assert!(reports().await?.is_empty());

    update!(image {
        withheld_at: laravel::now()
    })
    .await?;
    report(&app, &image, &people.colleague, "private")
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn reports_are_for_those_who_check_the_collection(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "private").await;
    let stranger = user().await?;
    let other = dataset_of(&stranger).await?;
    let reported = &reports().await?[0];

    for person in [&people.colleague, &stranger, &administrator().await?] {
        let page = page(&app, person).await;
        assert_eq!((&page["waiting"], &page["reports"]), (&json!(0), &json!([])));
        assert_eq!(page["reports_waiting"], 0);
        decide(&app, reported, person, "keep").await.assert_not_found();
    }
    for (person, name) in [(&people.owner, json!("secret.jpg")), (&people.editor, Value::Null)] {
        let page = page(&app, person).await;
        assert_eq!(page["reports_waiting"], 1);
        assert_eq!(page["reports"][0]["note"], "Behind the tree");
        assert_eq!(page["reports"][0]["photo"]["name"], name);
        // Who sent it stays between them and the system.
        let text = page["reports"].to_string();
        assert!(!text.contains(&people.colleague.name) && !text.contains(&people.colleague.email));
    }
    // The address names a collection that this person does not check: they learn nothing about it.
    let page = page_at(&app, &format!("/reports?dataset={}", other.id), &people.owner).await;
    assert_eq!((&page["dataset"], &page["waiting"]), (&Value::Null, &json!(1)));
    Ok(())
}

#[laravel::test]
async fn deleting_a_reported_photo_keeps_the_report(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "private").await;
    report(&app, &image, &people.editor, "offensive").await;
    let first = &reports().await?[0];

    // An editor decides about reports, but only the owner deletes.
    decide(&app, first, &people.editor, "delete")
        .await
        .assert_invalid(&["decision"]);
    decide(&app, first, &people.owner, "delete").await.assert_redirect();

    assert!(Image::find(image.id).await?.is_none());
    for report in reports().await? {
        assert_eq!((report.image_id, report.decision), (None, Some(Verdict::Deleted)));
        assert_eq!(report.decided_by, Some(people.owner.id));
    }
    assert_eq!(page(&app, &people.owner).await["waiting"], 0);
    Ok(())
}

#[laravel::test]
async fn nobody_reports_without_end(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "mistake")
        .await
        .assert_redirect();
    // The same again is no news.
    report(&app, &image, &people.colleague, "mistake")
        .await
        .assert_invalid(&["reason"]);

    feature::activate_with(settings::reports_per_day, NonZeroU32::new(2).expect("two")).await?;
    report(&app, &image, &people.colleague, "rights")
        .await
        .assert_redirect();
    report(&app, &image, &people.colleague, "private")
        .await
        .assert_invalid(&["reason"]);
    assert!(sees(&app, &image, Some(&people.colleague)).await);
    Ok(())
}

#[laravel::test]
async fn whoever_reports_learns_what_became_of_it(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "private").await;
    let sent = async |person: &User| page_at(&app, "/reports/mine", person).await["reports"]["data"].clone();

    let mine = sent(&people.colleague).await;
    assert_eq!(mine.as_array().map(Vec::len), Some(1));
    assert_eq!(
        (&mine[0]["reason"], &mine[0]["note"]),
        (&json!("private"), &json!("Behind the tree"))
    );
    assert_eq!(
        (&mine[0]["decision"], &mine[0]["dataset"]["title"]),
        (&Value::Null, &json!(people.dataset.title))
    );
    // It may be hidden now, so nothing leads to the photo.
    assert!(!mine.to_string().contains(&image.id.to_string()));

    decide(&app, &reports().await?[0], &people.editor, "withhold").await;
    let mine = sent(&people.colleague).await;
    assert_eq!(mine[0]["decision"], "withhold");
    let text = mine.to_string();
    assert!(!text.contains(&people.editor.name) && !text.contains(&people.editor.email));
    // Reports are nobody else's business.
    for person in [&people.owner, &people.editor, &administrator().await?] {
        assert_eq!(sent(person).await, json!([]));
    }

    // Whoever may no longer see the collection does not read its title either.
    Grant::query()
        .filter(Grant::user_id.eq(people.colleague.id))
        .delete()
        .await?;
    let mine = sent(&people.colleague).await;
    assert_eq!(
        (&mine[0]["dataset"], &mine[0]["decision"]),
        (&Value::Null, &json!("withhold"))
    );
    Ok(())
}

async fn overseen(app: &Application, admin: &User) -> Value {
    page_at(app, "/admin/reports", admin).await["reports"].clone()
}

/// The names of those who looked at a reported photo without being able to see it otherwise.
async fn looked_at() -> laravel::Result<Vec<String>> {
    let lines = AccessLog::query().filter(AccessLog::action.eq(Action::AdminOpenPhoto));

    Ok(lines
        .get()
        .await?
        .into_iter()
        .filter_map(|line| line.details)
        .map(|details| {
            let photo = "secret.jpg".to_owned();
            assert_eq!(details.deed, Deed::ReportedPhotoOpened { photo });
            details.by
        })
        .collect())
}

#[laravel::test]
async fn an_administrator_looks_at_reported_photos_only(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let admin = administrator().await?;
    let image = checked_photo(&people).await?;
    assert_eq!(overseen(&app, &admin).await, json!([]));
    report(&app, &image, &people.colleague, "private").await;
    let reported = &reports().await?[0];
    let address = format!("/admin/reports/{}/image", reported.id);

    let listed = overseen(&app, &admin).await;
    assert_eq!(
        (&listed[0]["owner"], &listed[0]["note"]),
        (&json!(people.owner.name), &json!("Behind the tree"))
    );
    let text = listed.to_string();
    let secrets = [
        &people.dataset.title,
        &people.dataset.id.to_string(),
        &image.id.to_string(),
        &image.name,
        &people.colleague.email,
    ];
    assert!(secrets.iter().all(|secret| !text.contains(*secret)), "{text}");
    // The list alone shows no photo.
    assert!(looked_at().await?.is_empty());

    let photo = app.get(&address).acting_as(&admin).await;
    photo.assert_ok().assert_header("cache-control", "private, no-store");
    assert_eq!(looked_at().await?, [admin.name_and_address()]);
    // It opens nothing else.
    assert!(!sees_photo(&app, &image, &admin).await);
    for person in [&people.owner, &people.editor, &people.colleague] {
        app.get(&address).acting_as(person).await.assert_not_found();
    }

    // Nobody but the owner and the editors sees a copy that is not checked, and others do not see it either.
    let set_state = async |state: ImageState| -> laravel::Result<()> {
        let mut image = Image::find_or_fail(image.id).await?;
        update!(image { state: state }).await?;
        Ok(())
    };
    set_state(ImageState::Cleaned).await?;
    app.get(&address).acting_as(&admin).await.assert_not_found();
    app.post(format!("/admin/reports/{}/decision", reported.id))
        .json(json!({ "decision": "keep", "run": image.current_run_id }))
        .acting_as(&admin)
        .await
        .assert_not_found();
    assert_eq!(overseen(&app, &admin).await, json!([]));
    set_state(ImageState::Checked).await?;

    decide(&app, reported, &people.owner, "keep").await;
    app.get(&address).acting_as(&admin).await.assert_not_found();
    assert_eq!(overseen(&app, &admin).await, json!([]));
    Ok(())
}

async fn sees_photo(app: &Application, image: &Image, person: &User) -> bool {
    let answer = app.get(format!("/images/{}/full", image.id)).acting_as(person).await;
    answer.status() == 200
}

#[laravel::test]
async fn looking_at_an_open_photo_is_nothing_special(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let admin = administrator().await?;
    let image = checked_photo(&people).await?;
    open(&people, Some(AgreedAccess::Public), None).await?;
    report(&app, &image, &people.colleague, "rights").await;
    app.get(format!("/admin/reports/{}/image", reports().await?[0].id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert!(looked_at().await?.is_empty());
    // It counts like any other look at the collection.
    let opened = AccessLog::query().filter(AccessLog::action.eq(Action::Open) & AccessLog::user_id.eq(admin.id));
    assert_eq!(opened.count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn an_administrator_keeps_or_withholds(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let admin = administrator().await?;
    let image = checked_photo(&people).await?;
    let decide = async |report: &ImageReport, decision: &str, run: Option<Uuid>| {
        app.post(format!("/admin/reports/{}/decision", report.id))
            .json(json!({ "decision": decision, "run": run }))
            .acting_as(&admin)
            .await
    };

    report(&app, &image, &people.colleague, "private").await;
    let reported = reports().await?.remove(0);
    for decision in ["delete", "corrected"] {
        decide(&reported, decision, image.current_run_id)
            .await
            .assert_invalid(&["decision"]);
    }
    decide(&reported, "keep", None).await.assert_status(409);
    decide(&reported, "keep", image.current_run_id).await.assert_redirect();
    assert!(sees(&app, &image, Some(&people.colleague)).await);

    app.travel(1.minutes());
    report(&app, &image, &people.colleague, "mistake").await;
    let reported = reports().await?.remove(0);
    decide(&reported, "withhold", image.current_run_id)
        .await
        .assert_redirect();
    assert!(!sees(&app, &image, Some(&people.colleague)).await);
    let line = AccessLog::query()
        .filter(AccessLog::action.eq(Action::Withhold))
        .first_or_fail()
        .await?;
    assert_eq!(line.details.map(|details| details.by), Some(admin.name_and_address()));
    // Nothing is left that would let them in.
    decide(&reported, "keep", image.current_run_id).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn those_who_check_get_an_email_at_once_if_a_photo_is_hidden(app: Application) -> laravel::Result<()> {
    set_up_email().await?;
    let mail = mail::fake();
    let people = people().await?;
    let image = checked_photo(&people).await?;

    report(&app, &image, &people.colleague, "private").await;
    mail.assert_sent_times::<PhotoReportedEmail>(2);
    for person in [&people.owner, &people.editor] {
        mail.assert_sent_to::<PhotoReportedEmail>(person);
    }
    let sent = mail.sent::<PhotoReportedEmail>();
    let text = sent[0].html().expect("a page");
    assert!(text.contains(&people.dataset.title), "{text}");
    // It says neither who reported it nor which photo it is.
    let secrets = [
        &people.colleague.name,
        &people.colleague.email,
        "secret.jpg",
        "Behind the tree",
    ];
    assert!(secrets.iter().all(|secret| !text.contains(*secret)), "{text}");

    // Another report about a photo that is hidden already can wait for the daily email.
    app.travel(1.hours());
    app.command("reports:tell").await.assert_successful();
    mail.assert_sent_times::<ReportsWaitEmail>(0);
    report(&app, &image, &people.editor, "offensive").await;
    mail.assert_sent_times::<PhotoReportedEmail>(2);
    app.travel(1.hours());
    app.command("reports:tell").await.assert_successful();
    // Whoever sent it knows.
    mail.assert_sent_times::<ReportsWaitEmail>(1);
    mail.assert_sent_to::<ReportsWaitEmail>(&people.owner);
    Ok(())
}

async fn set_up_email() -> laravel::Result<()> {
    let server = json!({"host": "mail.example.com", "from": "geotrove@example.com"});
    feature::activate_with(settings::mail_server, serde_json::from_value::<MailServer>(server)?).await
}

#[laravel::test]
async fn an_email_that_was_lost_is_made_up_for_a_day_later(app: Application) -> laravel::Result<()> {
    set_up_email().await?;
    let people = people().await?;
    let image = checked_photo(&people).await?;
    {
        // Nothing takes the emails out of this queue.
        let _queue = queue::fake();
        report(&app, &image, &people.colleague, "private").await;
    }

    let mail = mail::fake();
    app.command("reports:tell").await.assert_successful();
    mail.assert_sent_times::<ReportsWaitEmail>(0);
    app.travel(1.days());
    for _ in 0..2 {
        app.command("reports:tell").await.assert_successful();
        mail.assert_sent_times::<ReportsWaitEmail>(2);
    }
    Ok(())
}

#[laravel::test]
async fn other_reports_wait_for_one_email_a_day(app: Application) -> laravel::Result<()> {
    set_up_email().await?;
    let mail = mail::fake();
    let people = people().await?;
    let image = checked_photo(&people).await?;
    let mut editor = User::find_or_fail(people.editor.id).await?;
    update!(editor { wants_emails: false }).await?;
    let mut owner = User::find_or_fail(people.owner.id).await?;
    update!(owner { locale: "de" }).await?;

    report(&app, &image, &people.colleague, "mistake").await;
    report(&app, &image, &people.colleague, "rights").await;
    mail.assert_sent_times::<PhotoReportedEmail>(0);
    for _ in 0..2 {
        app.command("reports:tell").await.assert_successful();
        mail.assert_sent_times::<ReportsWaitEmail>(1);
    }
    mail.assert_sent_to::<ReportsWaitEmail>(&people.owner);
    let sent = mail.sent::<ReportsWaitEmail>();
    let text = sent[0].html().expect("a page");
    assert!(text.contains("2 Meldungen warten"), "{text}");
    Ok(())
}

#[laravel::test]
async fn an_email_that_waited_too_long_is_not_sent(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "private").await;
    let reported = &reports().await?[0];
    let tell = async |user_id: u64| {
        TellAboutReport {
            report_id: reported.id,
            user_id,
        }
        .dispatch_sync()
        .await?;
        TellAboutWaitingReports { user_id }.dispatch_sync().await
    };

    // Someone who may not check the collection learns nothing, whatever the job says.
    tell(people.colleague.id).await?;
    decide(&app, reported, &people.owner, "keep").await;
    tell(people.owner.id).await?;
    mail.assert_sent_times::<PhotoReportedEmail>(2);
    mail.assert_sent_times::<ReportsWaitEmail>(0);
    Ok(())
}

#[laravel::test]
async fn nobody_gets_the_same_news_every_day(app: Application) -> laravel::Result<()> {
    set_up_email().await?;
    let mail = mail::fake();
    let people = people().await?;
    let image = checked_photo(&people).await?;
    report(&app, &image, &people.colleague, "mistake").await;
    app.command("reports:tell").await.assert_successful();
    mail.assert_sent_times::<ReportsWaitEmail>(2);

    // As from a job that was sent twice. The report still waits, but it is no news.
    let user_id = people.owner.id;
    TellAboutWaitingReports { user_id }.dispatch_sync().await?;
    mail.assert_sent_times::<ReportsWaitEmail>(2);
    Ok(())
}
