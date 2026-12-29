//! Someone else looks at a dataset before everyone gets it, while the setting `reviewers` names a group.
//! `review_rights.rs` tests who that can be.

mod support;

use app::models::{AgreedAccess, ProjectAccess, Review};
use app::services::tokens::{self, Holder};
use app::services::{owners, projects, reviews};
use app::settings;
use laravel::feature;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use support::levels::offer_to_find;
use support::proposals::Scene;
use support::reviewing::{Case, corrected, is_released, readable, review_by, waiting};
use support::{administrator, dataset_of, editor, group_of, in_days, project_of, user, version_of};

#[laravel::test]
async fn a_dataset_is_public_only_after_someone_else_has_looked(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    for wish in [
        json!({ "agreed_access": "public" }),
        json!({ "public_from": in_days(3) }),
        json!({ "on_request": true }),
        json!({ "agreed_access": "internal", "on_request": true }),
    ] {
        case.set(wish.clone()).await.assert_invalid(&["review"]);
        let dataset = case.now().await?;
        assert!(!dataset.is_meant_for_everyone(), "{wish}");
        assert_eq!(dataset.agreed_access, None);
    }
    // What does not go to everyone needs nobody.
    case.set(json!({ "agreed_access": "internal" })).await.assert_valid(&[]);
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);

    let review = case
        .send(json!({ "agreed_access": "public", "review_note": "From the field trip" }))
        .await?;
    assert_eq!(review.note.as_deref(), Some("From the field trip"));
    assert!(!case.is_seen_by(None).await);
    assert!(case.is_seen_by(Some(&case.reviewer)).await);
    assert!(case.downloads(&case.version, &case.reviewer).await);

    case.approve(&review).await?.assert_valid(&[]);
    assert!(case.is_seen_by(None).await);
    let decided = Review::find_or_fail(review.id).await?;
    assert_eq!(
        (decided.approved, decided.decided_by),
        (Some(true), Some(case.reviewer.id))
    );

    // What was approved can be saved, closed and opened less without another one, but not opened again.
    case.set(json!({ "agreed_access": "public" })).await.assert_valid(&[]);
    case.set(json!({ "on_request": true })).await.assert_valid(&[]);
    case.set(json!({ "agreed_access": "public" }))
        .await
        .assert_invalid(&["review"]);

    Ok(())
}

#[laravel::test]
async fn a_day_that_comes_opens_only_what_was_approved(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let review = case.send(json!({ "public_from": in_days(2) })).await?;
    case.approve(&review).await?.assert_valid(&[]);
    assert!(!case.is_seen_by(None).await);
    // Approved, but not public yet.
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);

    // Later is less than was approved, and sooner is more.
    case.set(json!({ "public_from": in_days(5) })).await.assert_valid(&[]);
    case.set(json!({ "public_from": in_days(1) }))
        .await
        .assert_invalid(&["review"]);
    case.app.travel(6.days());
    assert!(case.is_seen_by(None).await);

    case.set(json!({})).await.assert_valid(&[]);
    let review = case.send(json!({ "public_from": in_days(1) })).await?;
    case.app.travel(2.days());
    assert!(!case.is_seen_by(None).await);
    case.approve(&review).await?.assert_valid(&[]);
    assert!(case.is_seen_by(None).await);

    Ok(())
}

#[laravel::test]
async fn a_refusal_says_why_and_changes_nothing(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let review = case.send(json!({ "agreed_access": "public" })).await?;
    for form in [
        json!({}),
        json!({ "approved": false }),
        json!({ "approved": false, "answer": " " }),
    ] {
        let answer = case.decide(&review, &case.reviewer, form).await;
        assert!(answer.session("errors").is_some() || answer.status() == 422);
    }
    assert!(case.is_seen_by(Some(&case.reviewer)).await);

    case.decide(
        &review,
        &case.reviewer,
        json!({ "approved": false, "answer": "It names people" }),
    )
    .await
    .assert_valid(&[]);
    assert!(!case.is_seen_by(None).await);
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);
    assert!(!case.now().await?.is_meant_for_everyone());
    let decided = Review::find_or_fail(review.id).await?;
    assert_eq!(decided.answer.as_deref(), Some("It names people"));
    // The first decision counts.
    case.approve(&review).await?.assert_not_found();

    // The owner can send it again.
    case.send(json!({ "agreed_access": "public" })).await?;

    Ok(())
}

#[laravel::test]
async fn a_new_version_of_a_public_dataset_waits_for_a_review(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let version = corrected(&case.app, &case.dataset).await?;
    let changes = user().await?;
    editor(&case.dataset, &changes, None).await?;
    let script = tokens::issue(&case.owner, "Script", Holder::Script, true, 30).await?;
    case.publish().await?;

    for person in [&case.owner, &changes] {
        case.release(&version, person, json!({}))
            .await
            .assert_invalid(&["review"]);
    }
    let by_script = case
        .app
        .post(format!("/api/versions/{}/release", version.id))
        .token(script.plain_text())
        .await;
    by_script.assert_unprocessable();
    // An editor would let the reviewers in, which is for the owner to decide.
    case.release(&version, &changes, json!({ "review": true }))
        .await
        .assert_invalid(&["review"]);
    assert!(!is_released(&version).await?);
    assert!(!case.downloads(&version, &case.reviewer).await);

    case.release(
        &version,
        &case.owner,
        json!({ "review": true, "review_note": "Better" }),
    )
    .await
    .assert_valid(&[]);
    let review = waiting().await?;
    assert_eq!(review.version_id, Some(version.id));
    assert!(case.downloads(&version, &case.reviewer).await);
    assert!(!case.downloads(&version, &user().await?).await);
    let page = case
        .app
        .get(format!("/datasets/{}/versions/{}", case.dataset.id, version.number));
    page.acting_as(&case.reviewer).await.assert_ok();

    case.approve(&review).await?.assert_valid(&[]);
    assert!(is_released(&version).await?);
    assert!(case.downloads(&version, &user().await?).await);

    Ok(())
}

/// Its project can be opened to everyone later, without asking the owner again.
#[laravel::test]
async fn a_new_version_is_reviewed_also_while_only_members_see_the_dataset(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let project = case.in_project(ProjectAccess::Shared, None).await?;
    let version = corrected(&case.app, &case.dataset).await?;
    let review = case
        .send(json!({ "project": project.id, "agreed_access": "public" }))
        .await?;
    case.approve(&review).await?.assert_valid(&[]);
    assert!(!case.is_seen_by(None).await);

    case.release(&version, &case.owner, json!({}))
        .await
        .assert_invalid(&["review"]);
    case.release(&version, &case.owner, json!({ "review": true }))
        .await
        .assert_valid(&[]);
    case.approve(&waiting().await?).await?.assert_valid(&[]);
    assert!(is_released(&version).await?);

    // Everything in it has been reviewed.
    case.open_project(&project).await.assert_valid(&[]);
    assert!(case.is_seen_by(None).await);

    Ok(())
}

#[laravel::test]
async fn a_proposal_of_an_assistant_cannot_go_around_a_review(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let group = group_of(&[&scene.grace]).await?;
    review_by(&group.name).await?;
    readable(&scene.app, &scene.dataset).await?;

    let publish = scene.propose("publish_dataset", json!({})).await;
    let shown = scene.page(&publish).await;
    assert!(
        shown["proposal"]["blocked"]
            .as_str()
            .expect("a reason")
            .contains(&group.name),
        "{shown}"
    );
    scene
        .answer(&publish, json!({ "seen": shown["seen"], "confirmed": true }))
        .await
        .assert_invalid(&["seen"]);
    assert!(!scene.grace_sees_it().await);

    // Everyone may see it since before anyone reviewed.
    let mut dataset = scene.dataset.clone();
    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    let version = corrected(&scene.app, &dataset).await?;
    let release = scene
        .propose("release_version", json!({ "version_id": version.id }))
        .await;
    let shown = scene.page(&release).await;
    scene.confirm(&release, &shown["seen"]).await.assert_invalid(&["seen"]);
    assert!(!is_released(&version).await?);

    Ok(())
}

#[laravel::test]
async fn an_approval_counts_for_what_was_seen(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let review = case.send(json!({ "agreed_access": "public" })).await?;
    let seen = reviews::seen(&review, &case.now().await?).await?;
    let approve = async || {
        case.decide(&review, &case.reviewer, json!({ "approved": true, "seen": seen }))
            .await
    };

    let mut dataset = case.now().await?;
    update!(dataset {
        description: "Now with names"
    })
    .await?;
    approve().await.assert_invalid(&["seen"]);
    let mut dataset = case.now().await?;
    update!(dataset {
        description: case.dataset.description.clone()
    })
    .await?;

    let mut version = case.version.clone();
    update!(version {
        withdrawn_at: laravel::now()
    })
    .await?;
    approve().await.assert_invalid(&["seen"]);
    update!(version {
        withdrawn_at: None::<Timestamp>
    })
    .await?;

    // One that waits opens nothing.
    let other = corrected(&case.app, &case.dataset).await?;
    assert_eq!(reviews::seen(&review, &case.now().await?).await?, seen);
    // The owner has not seen that this one opens too, so nobody can approve it for them.
    case.release(&other, &case.owner, json!({})).await.assert_valid(&[]);
    approve().await.assert_invalid(&["seen"]);
    case.approve(&review).await?.assert_invalid(&["seen"]);
    assert!(!case.is_seen_by(None).await);
    assert!(case.is_seen_by(Some(&case.reviewer)).await);

    Ok(())
}

/// Whoever changes who sees the dataset does not want what they have sent before.
#[laravel::test]
async fn another_choice_of_the_owner_ends_the_review(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let review = case.send(json!({ "agreed_access": "public" })).await?;
    let mut again = json!({ "on_request": true });
    again["review"] = json!(true);
    case.set(again).await.assert_invalid(&["review"]);

    case.set(json!({ "agreed_access": "internal" })).await.assert_valid(&[]);
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);
    case.approve(&review).await?.assert_not_found();

    let review = case.send(json!({ "agreed_access": "public" })).await?;
    owners::hand_over(&administrator().await?, case.dataset.id, &user().await?).await?;
    case.approve(&review).await?.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn deleting_the_project_ends_the_review(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let project = case.in_project(ProjectAccess::Public, None).await?;
    let review = case
        .send(json!({ "project": project.id, "agreed_access": "public" }))
        .await?;
    projects::delete(&project).await?;
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);
    case.approve(&review).await?.assert_not_found();

    // Also if the dataset was only to go there.
    let (project, other) = (
        project_of(&case.owner, ProjectAccess::Shared).await?,
        project_of(&case.owner, ProjectAccess::Shared).await?,
    );
    let review = case
        .send(json!({ "project": project.id, "agreed_access": "public" }))
        .await?;
    projects::delete(&other).await?;
    let seen = reviews::seen(&review, &case.now().await?).await?;
    case.open_project(&project).await.assert_valid(&[]);
    assert_ne!(reviews::seen(&review, &case.now().await?).await?, seen);
    projects::delete(&project).await?;
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);

    Ok(())
}

#[laravel::test]
async fn what_was_agreed_before_stays_but_opens_no_further(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let project = case
        .in_project(ProjectAccess::Shared, Some(AgreedAccess::Public))
        .await?;

    // Only opening it to everyone is refused.
    case.open_project(&project).await.assert_invalid(&["access"]);
    let renamed = case
        .app
        .patch(format!("/projects/{}", project.id))
        .json(json!({ "name": "Glaciers", "access": "internal" }));
    renamed.acting_as(&case.owner).await.assert_valid(&[]);
    // Nor does the dataset get to everyone by moving.
    let public = project_of(&case.owner, ProjectAccess::Public).await?;
    let move_it = json!({ "project": public.id, "agreed_access": "public" });
    case.set(move_it).await.assert_invalid(&["review"]);
    assert!(!case.is_seen_by(None).await);

    // Its owner sends it as it stands.
    let as_it_is = json!({ "project": project.id, "agreed_access": "public" });
    case.set(as_it_is.clone()).await.assert_valid(&[]);
    assert_eq!(Review::query().count().await?, 0);
    let review = case.send(as_it_is).await?;
    case.approve(&review).await?.assert_valid(&[]);
    case.open_project(&project).await.assert_valid(&[]);
    assert!(case.is_seen_by(None).await);

    Ok(())
}

#[laravel::test]
async fn turning_reviews_on_changes_nothing_that_everyone_has(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    feature::deactivate(settings::reviewers).await?;
    // Without the setting nobody is asked, also if a page sends that.
    case.set(json!({ "agreed_access": "public", "review": true }))
        .await
        .assert_valid(&[]);
    assert_eq!(Review::query().count().await?, 0);
    assert!(case.is_seen_by(None).await);
    let next = corrected(&case.app, &case.dataset).await?;
    case.release(&next, &case.owner, json!({ "review": true }))
        .await
        .assert_valid(&[]);
    assert!(is_released(&next).await?);

    review_by(&case.group.name).await?;
    assert!(case.is_seen_by(None).await);
    case.set(json!({ "agreed_access": "public" })).await.assert_valid(&[]);
    let public = project_of(&case.owner, ProjectAccess::Public).await?;
    let versions = [case.version.id, next.id];
    case.set(json!({ "project": public.id, "agreed_access": "public", "versions": versions }))
        .await
        .assert_valid(&[]);
    assert!(case.is_seen_by(None).await);

    // One that everyone may find on a day before that is the same.
    let other = dataset_of(&case.owner).await?;
    version_of(&other).await?;
    offer_to_find(&other).await?;
    case.app
        .get(format!("/datasets/{}", other.id))
        .await
        .assert_inertia()
        .component("datasets/found");

    Ok(())
}

/// There is nothing left to decide then, so nobody has a reason to see it.
#[laravel::test]
async fn a_review_of_a_version_ends_when_it_is_released_or_withdrawn(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let project = case
        .in_project(ProjectAccess::Shared, Some(AgreedAccess::Public))
        .await?;
    assert!(!case.is_seen_by(None).await, "{}", project.id);
    let ask = async |version| {
        let sent = case.release(version, &case.owner, json!({ "review": true })).await;
        sent.assert_valid(&[]);
        assert!(case.is_seen_by(Some(&case.reviewer)).await);
    };

    let version = corrected(&case.app, &case.dataset).await?;
    ask(&version).await;
    case.app
        .post(format!("/versions/{}/withdraw", version.id))
        .acting_as(&case.owner)
        .await
        .assert_valid(&[]);
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);

    let version = corrected(&case.app, &case.dataset).await?;
    ask(&version).await;
    feature::deactivate(settings::reviewers).await?;
    case.release(&version, &case.owner, json!({})).await.assert_valid(&[]);
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);

    Ok(())
}

/// What is released while nobody reviews does not count as reviewed later.
#[laravel::test]
async fn an_approval_does_not_hold_for_what_was_released_without_one(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let project = case.in_project(ProjectAccess::Shared, None).await?;
    let version = corrected(&case.app, &case.dataset).await?;
    let review = case
        .send(json!({ "project": project.id, "agreed_access": "public" }))
        .await?;
    case.approve(&review).await?.assert_valid(&[]);

    feature::deactivate(settings::reviewers).await?;
    case.release(&version, &case.owner, json!({})).await.assert_valid(&[]);
    review_by(&case.group.name).await?;
    case.open_project(&project).await.assert_invalid(&["access"]);

    Ok(())
}
