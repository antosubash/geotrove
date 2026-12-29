//! Datasets that become public on a date that their owner has set.
mod support;

use app::models::{AgreedAccess, Dataset, DatasetVersion, ProjectAccess, Role};
use app::services::tokens::Holder;
use app::services::versions;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::Timestamp;
use serde_json::Value;
use support::assistants::token;
use support::levels::{open, open_from};
use support::raster::{elevation, raster_version};
use support::{People, in_days, member, people, project_of};

/// The people, with a dataset that is ready to be opened.
async fn ready(app: &Application) -> laravel::Result<(People, DatasetVersion)> {
    let people = people().await?;
    let (_dir, file) = elevation();
    let version = raster_version(app, &people.dataset, &file).await?;

    Ok((people, version))
}

fn set(app: &Application, people: &People, wish: Value) -> TestRequest {
    app.patch(format!("/datasets/{}/project", people.dataset.id))
        .json(wish)
        .acting_as(&people.owner)
}

async fn page(app: &Application, people: &People, who: Option<&str>) -> TestResponse {
    let request = app.get(format!("/datasets/{}", people.dataset.id));
    match who {
        Some(who) => request.acting_as(people.named(who)).await,
        None => request.await,
    }
}

async fn stored(people: &People) -> laravel::Result<(Option<AgreedAccess>, Option<Timestamp>)> {
    let dataset = Dataset::find_or_fail(people.dataset.id).await?;

    Ok((dataset.agreed_access, dataset.public_from))
}

#[laravel::test]
async fn a_dataset_opens_at_the_moment_that_its_owner_has_confirmed(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    let moment: Timestamp = laravel::now().plus(2.hours()).into();
    let mut wish = json!({ "project": null, "public_from": moment });

    set(&app, &people, wish.clone()).await.assert_invalid(&["confirmed"]);
    wish["confirmed"] = json!(true);
    wish["versions"] = json!([laravel::str::uuid7()]);
    set(&app, &people, wish.clone()).await.assert_invalid(&["confirmed"]);
    assert_eq!(stored(&people).await?, (None, None));
    wish["versions"] = json!([version.id]);
    set(&app, &people, wish).await.assert_valid(&[]);

    app.travel_to(moment.minus(1.seconds()));
    page(&app, &people, None).await.assert_not_found();
    assert_eq!(
        app.get("/catalog").await.assert_inertia().prop("results.total"),
        Some(&json!(0))
    );
    app.travel_to(moment);
    page(&app, &people, None).await.assert_ok();
    assert_eq!(
        app.get("/catalog").await.assert_inertia().prop("results.total"),
        Some(&json!(1))
    );
    app.get(format!("/versions/{}/download", version.id)).await.assert_ok();

    // From now on it is as if the owner had made it public, so saving that asks nothing, and closing it works.
    set(&app, &people, json!({ "project": null, "agreed_access": "public" }))
        .await
        .assert_valid(&[]);
    assert_eq!(stored(&people).await?, (Some(AgreedAccess::Public), None));
    open_from(&people, in_days(-1), None).await?;
    set(&app, &people, json!({ "project": null, "agreed_access": null }))
        .await
        .assert_valid(&[]);
    assert_eq!(stored(&people).await?, (None, None));
    page(&app, &people, None).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_date_that_cannot_work_is_refused(app: Application) -> laravel::Result<()> {
    let (people, mut version) = ready(&app).await?;
    let wish =
        |moment: Value| json!({ "project": null, "public_from": moment, "confirmed": true, "versions": [version.id] });

    set(&app, &people, wish(json!(in_days(-1))))
        .await
        .assert_invalid(&["public_from"]);
    set(&app, &people, wish(json!("soon")))
        .await
        .assert_invalid(&["public_from"]);

    // Nobody could see first what would open.
    let wish = wish(json!(in_days(1)));
    update!(version {
        withdrawn_at: laravel::now()
    })
    .await?;
    set(&app, &people, wish).await.assert_invalid(&["public_from"]);
    assert_eq!(stored(&people).await?, (None, None));

    Ok(())
}

/// An old date must never open a dataset that its owner has closed since.
#[laravel::test]
async fn whatever_closes_a_dataset_also_ends_the_date(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    let own = project_of(&people.owner, ProjectAccess::Public).await?;
    member(&people.project, &people.owner, Role::Contributor, None).await?;
    let here = people.project.id;

    for (case, wish) in [
        ("a lower level", json!({ "project": here, "agreed_access": null })),
        ("another project", json!({ "project": own.id })),
        ("no project", json!({ "project": null })),
    ] {
        open(&people, Some(AgreedAccess::Shared), Some(ProjectAccess::Public)).await?;
        let mut dataset = Dataset::find_or_fail(people.dataset.id).await?;
        update!(dataset {
            public_from: in_days(1)
        })
        .await?; // As the database keeps it, without the nanoseconds.
        let date = stored(&people).await?.1;

        // Sent along from an open page, the date needs a new confirmation.
        let mut kept = wish.clone();
        kept["public_from"] = json!(date);
        set(&app, &people, kept).await.assert_invalid(&[]);
        assert_eq!(stored(&people).await?.1, date, "{case}");

        set(&app, &people, wish).await.assert_valid(&[]);
        assert_eq!(stored(&people).await?, (None, None), "{case}");
    }
    app.travel(2.days());
    page(&app, &people, None).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn saving_the_same_date_asks_nothing_and_another_one_does(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    open_from(&people, in_days(3), None).await?;
    let (_, date) = stored(&people).await?;

    set(&app, &people, json!({ "project": null, "public_from": date }))
        .await
        .assert_valid(&[]);
    assert_eq!(stored(&people).await?, (None, date));
    set(&app, &people, json!({ "project": null, "public_from": in_days(1) }))
        .await
        .assert_invalid(&["confirmed"]);
    assert_eq!(stored(&people).await?, (None, date));

    Ok(())
}

#[laravel::test]
async fn only_someone_who_may_put_datasets_into_the_project_sets_a_date(app: Application) -> laravel::Result<()> {
    let (people, version) = ready(&app).await?;
    open(&people, Some(AgreedAccess::Shared), Some(ProjectAccess::Shared)).await?;
    let wish = json!({
        "project": people.project.id, "agreed_access": "shared", "public_from": in_days(1),
        "confirmed": true, "versions": [version.id],
    });

    set(&app, &people, wish.clone()).await.assert_not_found();
    member(&people.project, &people.owner, Role::Contributor, None).await?;
    set(&app, &people, wish).await.assert_valid(&[]);
    app.travel(2.days());
    // The project still keeps it to its members.
    page(&app, &people, None).await.assert_not_found();
    page(&app, &people, Some("project member")).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn only_the_owner_learns_the_date(app: Application) -> laravel::Result<()> {
    let (people, _) = ready(&app).await?;
    open(&people, Some(AgreedAccess::Internal), None).await?;
    let mut dataset = Dataset::find_or_fail(people.dataset.id).await?;
    update!(dataset {
        public_from: in_days(1)
    })
    .await?; // As the database keeps it, without the nanoseconds.
    let date = stored(&people).await?.1;
    let date = json!(date);

    page(&app, &people, Some("owner"))
        .await
        .assert_inertia()
        .equals("owner.public_from", date.clone())
        .equals("owner.seen_by", "staff");
    for who in ["colleague", "staff"] {
        let response = page(&app, &people, Some(who)).await;
        response.assert_ok().assert_inertia().equals("owner", json!(null));
        assert!(!response.text().contains(date.as_str().expect("a date")), "{who}");
    }
    for person in [&people.owner, &people.colleague] {
        let token = token(person, Holder::Script).await?;
        let response = app
            .get(format!("/api/datasets/{}", people.dataset.id))
            .token(token.plain_text())
            .await;
        response.assert_ok();
        assert!(!response.text().contains("public_from"));
    }
    // Then it is over, and the page only says that the dataset is public.
    app.travel(1.days());
    page(&app, &people, Some("owner"))
        .await
        .assert_inertia()
        .equals("owner.public_from", json!(null))
        .equals("owner.agreed_access", "public")
        .equals("owner.seen_by", "everyone");

    Ok(())
}

/// Otherwise an assistant could put a file there that everyone gets on that day.
#[laravel::test]
async fn the_file_of_an_assistant_waits_if_a_date_is_set(_app: Application) -> laravel::Result<()> {
    let people = people().await?;
    support::assistants::arrange_for_assistants("public from tomorrow", &people).await?;
    let mut version = support::version_of(&people.dataset).await?;
    update!(version {
        released_at: None::<Timestamp>,
        needs_release: true
    })
    .await?;

    assert_eq!(versions::release_date(&version).await?, None);
    open(&people, None, None).await?;
    assert!(versions::release_date(&version).await?.is_some());

    Ok(())
}
