//! Who reviews a dataset before everyone gets it, what they see of it, and what its owner learns of them.

mod support;

use app::models::{AccessLog, Action, Deed, Group, GroupMember, Review, User};
use app::policies::Visitor;
use app::services::reviews;
use app::services::tokens::{self, Holder};
use laravel::model::update;
use laravel::testing::prelude::*;
use support::photos::{archive_of, check, covered_photo};
use support::reviewing::{Case, readable};
use support::{administrator, editor, join, user};

#[laravel::test]
async fn nobody_reviews_what_is_theirs_and_no_administrator_reviews(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let (admin, changes) = (administrator().await?, user().await?);
    editor(&case.dataset, &changes, None).await?;
    for person in [&case.owner, &admin, &changes] {
        join(&case.group, person).await?;
    }
    let review = case.send(json!({ "agreed_access": "public" })).await?;
    let seen = reviews::seen(&review, &case.now().await?).await?;

    assert!(!case.is_seen_by(Some(&admin)).await);
    assert!(!case.downloads(&case.version, &admin).await);
    for person in [&case.owner, &admin, &changes, &user().await?] {
        for approved in [true, false] {
            let form = json!({ "approved": approved, "seen": seen, "answer": "Fine" });
            case.decide(&review, person, form).await.assert_not_found();
        }
    }
    // Nobody would see who reads along.
    for holder in [Holder::Script, Holder::Assistant] {
        let token = tokens::issue(&case.reviewer, "Mine", holder, true, 30).await?;
        case.app
            .get(format!("/api/datasets/{}", case.dataset.id))
            .token(token.plain_text())
            .await
            .assert_not_found();
    }

    // Without the one who may, there is nobody to send it to.
    case.app
        .delete(format!("/reviews/{}", review.id))
        .acting_as(&case.owner)
        .await
        .assert_valid(&[]);
    leave(&case.group, &case.reviewer).await?;
    case.set(json!({ "agreed_access": "public", "review": true }))
        .await
        .assert_invalid(&["review"]);
    assert_eq!(Review::query().count().await?, 0);

    Ok(())
}

async fn leave(group: &Group, person: &User) -> laravel::Result<()> {
    let membership = GroupMember::group_id.eq(group.id) & GroupMember::user_id.eq(person.id);
    GroupMember::query().filter(membership).delete().await?;

    Ok(())
}

#[laravel::test]
async fn a_reviewer_sees_it_only_while_it_waits_for_them(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let review = case.send(json!({ "agreed_access": "public" })).await?;
    assert!(case.is_seen_by(Some(&case.reviewer)).await);

    leave(&case.group, &case.reviewer).await?;
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);
    case.approve(&review).await?.assert_not_found();
    join(&case.group, &case.reviewer).await?;

    let taken_back = |person: &User| case.app.delete(format!("/reviews/{}", review.id)).acting_as(person);
    taken_back(&case.reviewer).await.assert_not_found();
    taken_back(&case.owner).await.assert_valid(&[]);
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);
    case.approve(&review).await?.assert_not_found();

    Ok(())
}

/// Its owner can make it available again later, and nobody would ask then.
#[laravel::test]
async fn a_reviewer_also_reads_an_older_version_that_is_withdrawn(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let mut old = case.version.clone();
    update!(old {
        withdrawn_at: laravel::now()
    })
    .await?;
    let new = readable(&case.app, &case.dataset).await?;
    case.send(json!({ "agreed_access": "public", "versions": [old.id, new.id] }))
        .await?;

    assert!(case.downloads(&old, &case.reviewer).await);
    let page = case.app.get(format!("/datasets/{}/versions/1", case.dataset.id));
    page.acting_as(&case.reviewer)
        .await
        .assert_inertia()
        .equals("versions.shown.name", old.original_name.as_str());

    Ok(())
}

#[laravel::test]
async fn a_reviewer_sees_only_the_checked_photos_of_a_collection(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    case.version.clone().delete().await?;
    let archive = archive_of(&case.dataset).await?;
    let checked = covered_photo(&archive, "checked.jpg", &json!([])).await?;
    check(&checked).await?;
    let unchecked = covered_photo(&archive, "unchecked.jpg", &json!([])).await?;
    let review = case.send(json!({ "agreed_access": "public", "versions": [] })).await?;

    let photo = |id| {
        let url = format!("/images/{id}/small");
        case.app.get(url).acting_as(&case.reviewer)
    };
    photo(checked.id).await.assert_ok();
    photo(unchecked.id).await.assert_not_found();
    photo(laravel::str::uuid7()).await.assert_not_found();

    // One that someone checks in the meantime needs no other review.
    check(&unchecked).await?;
    case.approve(&review).await?.assert_valid(&[]);
    assert!(case.is_seen_by(None).await);

    Ok(())
}

#[laravel::test]
async fn the_owner_reads_in_the_log_who_can_review_and_who_looked(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let (admin, person) = (administrator().await?, user().await?);
    let members = format!("/admin/groups/{}/members", case.group.id);
    let add = async |person: &User| {
        let form = case.app.post(&members).form([("email", person.email.as_str())]);
        form.acting_as(&admin).await.assert_valid(&[]);
    };
    let changes = async || {
        AccessLog::query()
            .filter(AccessLog::dataset_id.eq(case.dataset.id) & AccessLog::action.eq(Action::GroupChange))
            .count()
            .await
    };
    add(&person).await;
    assert_eq!(changes().await?, 0);

    case.send(json!({ "agreed_access": "public" })).await?;
    add(&user().await?).await;
    assert_eq!(changes().await?, 1);
    case.app
        .delete(format!("{members}/{}", person.id))
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert_eq!(changes().await?, 2);

    add(&person).await;
    assert!(case.is_seen_by(Some(&person)).await);
    let opened = AccessLog::query()
        .filter(AccessLog::user_id.eq(person.id) & AccessLog::action.eq(Action::Open))
        .first_or_fail()
        .await?;
    let group = case.group.name.clone();
    assert_eq!(
        opened.details.expect("how they got in").deed,
        Deed::ThroughGroup { group }
    );

    // An editor in the group does not come in through it.
    let changes = user().await?;
    editor(&case.dataset, &changes, None).await?;
    add(&changes).await;
    assert!(case.is_seen_by(Some(&changes)).await);
    let opened = AccessLog::query()
        .filter(AccessLog::user_id.eq(changes.id) & AccessLog::action.eq(Action::Open))
        .first_or_fail()
        .await?;
    assert!(opened.details.is_none());

    Ok(())
}

#[laravel::test]
async fn nothing_is_published_while_nobody_can_review(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let review = case.send(json!({ "agreed_access": "public" })).await?;
    case.group.clone().delete().await?;
    assert!(!case.is_seen_by(Some(&case.reviewer)).await);
    case.approve(&review).await?.assert_not_found();
    case.app
        .delete(format!("/reviews/{}", review.id))
        .acting_as(&case.owner)
        .await
        .assert_valid(&[]);

    for wish in [
        json!({ "agreed_access": "public" }),
        json!({ "agreed_access": "public", "review": true }),
    ] {
        case.set(wish).await.assert_invalid(&["review"]);
    }
    assert!(!case.is_seen_by(None).await);

    Ok(())
}

/// The tests share one connection, so the second one comes with an old copy of the review.
#[laravel::test]
async fn two_reviewers_make_one_decision(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let other = user().await?;
    join(&case.group, &other).await?;
    let review = case.send(json!({ "agreed_access": "public" })).await?;
    let seen = reviews::seen(&review, &case.now().await?).await?;
    case.decide(&review, &case.reviewer, json!({ "approved": false, "answer": "No" }))
        .await
        .assert_valid(&[]);

    let decision = serde_json::from_value(json!({ "approved": true, "seen": seen }))?;
    let visitor = Visitor::in_browser(Some(other));
    let late = reviews::decide(&visitor, &review, decision).await;
    assert_eq!(late.expect_err("too late").status(), 404);
    assert!(!case.is_seen_by(None).await);
    let owner = Visitor::in_browser(Some(case.owner.clone()));
    assert!(reviews::take_back(&owner, &review).await.is_err());

    Ok(())
}
