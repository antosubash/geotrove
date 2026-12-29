//! What the pages tell the people who review and the owner of a dataset. `reviews.rs` tests the rule itself.

mod support;

use app::models::{AgreedAccess, ProjectAccess, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;
use support::reviewing::{Case, corrected, waiting};
use support::{administrator, editor, in_days, join, user};

/// What waits for a person, as their page lists it.
async fn listed(case: &Case, person: &User) -> Vec<Value> {
    let page = case.app.get("/reviews").acting_as(person).await;
    let props = page.assert_inertia().component("reviews/index").page().props.clone();
    // The number in the menu is counted in another way.
    assert_eq!(props["reviews_waiting"], props["reviews"]["total"]);

    props["reviews"]["data"].as_array().expect("a list").clone()
}

async fn props(case: &Case, path: &str, person: &User) -> Value {
    let page = case.app.get(path).acting_as(person).await;
    serde_json::to_value(&page.assert_inertia().page().props).expect("props")
}

#[laravel::test]
async fn a_reviewer_reads_what_everyone_would_get_and_decides(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    assert!(listed(&case, &case.reviewer).await.is_empty());

    case.in_project(ProjectAccess::Shared, None).await?;
    let project = case.now().await?.project_id;
    let day = in_days(3);
    let review = case
        .send(json!({
            "project": project, "agreed_access": "internal", "public_from": day, "on_request": true,
            "terms": "Only for research",
            "review_note": "From the field trip",
        }))
        .await?;

    let waiting = listed(&case, &case.reviewer).await;
    assert_eq!(waiting.len(), 1);
    let shown = &waiting[0];
    assert_eq!(shown["id"], review.id.to_string());
    assert_eq!(shown["owner"], case.owner.name);
    assert_eq!(shown["note"], "From the field trip");
    assert_eq!(shown["dataset"]["title"], case.dataset.title);
    assert_eq!(
        shown["asks"],
        json!({ "kind": "open", "is_public": false, "public_from": shown["asks"]["public_from"],
            "on_request": true, "terms": "Only for research", "waits_for_project": true })
    );
    assert!(shown["asks"]["public_from"].is_string());
    assert_eq!(shown["versions"][0]["name"], case.version.original_name);
    assert_eq!(shown["has_changed"], false);
    let page = props(&case, &format!("/datasets/{}", case.dataset.id), &case.reviewer).await;
    assert_eq!(page["viewer"]["reviews"], true);

    // The owner, an administrator in the group and everyone else read nothing.
    let admin = administrator().await?;
    join(&case.group, &admin).await?;
    for person in [&case.owner, &admin, &user().await?] {
        assert!(listed(&case, person).await.is_empty());
    }

    let mut dataset = case.now().await?;
    update!(dataset {
        description: "Something else".to_owned()
    })
    .await?;
    let shown = listed(&case, &case.reviewer).await.remove(0);
    assert_eq!(shown["has_changed"], true);

    // What the page got is what the approval sends back.
    let done = case
        .decide(
            &review,
            &case.reviewer,
            json!({ "approved": true, "seen": shown["seen"] }),
        )
        .await;
    done.assert_valid(&[]);
    assert_eq!(case.now().await?.agreed_access, Some(AgreedAccess::Internal));
    assert!(listed(&case, &case.reviewer).await.is_empty());

    Ok(())
}

#[laravel::test]
async fn the_owner_reads_who_reviews_and_what_became_of_it(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let path = format!("/datasets/{}", case.dataset.id);
    let page = props(&case, &format!("{path}/project"), &case.owner).await;
    assert_eq!(page["reviewers"], case.group.name);
    assert_eq!(page["review"], Value::Null);
    assert_eq!(page["dataset"]["is_reviewed"], false);

    let review = case.send(json!({ "agreed_access": "public" })).await?;
    for page in [&format!("{path}/project"), &path] {
        let page = props(&case, page, &case.owner).await;
        let shown = if page["review"].is_null() {
            &page["owner"]["review"]
        } else {
            &page["review"]
        };
        assert_eq!(shown["id"], review.id.to_string());
        assert_eq!(shown["group"], case.group.name);
        assert_eq!(shown["asks"]["is_public"], true);
        assert_eq!(shown["approved"], Value::Null);
    }

    case.decide(
        &review,
        &case.reviewer,
        json!({ "approved": false, "answer": "Too much" }),
    )
    .await
    .assert_valid(&[]);
    let page = props(&case, &format!("{path}/project"), &case.owner).await;
    assert_eq!(page["review"]["approved"], false);
    assert_eq!(page["review"]["answer"], "Too much");
    assert_eq!(page["review"]["decided_by"], case.reviewer.name);

    // An approval says nothing any more once everyone has got the dataset without one.
    case.publish().await?;
    let shown = async || props(&case, &format!("{path}/project"), &case.owner).await["review"].clone();
    assert_eq!(shown().await["approved"], true);
    let mut dataset = case.now().await?;
    update!(dataset {
        reviewed_at: None::<Timestamp>
    })
    .await?;
    assert_eq!(shown().await, Value::Null);

    // What an owner wrote is not for the next one.
    let next = user().await?;
    update!(dataset {
        reviewed_at: laravel::now(),
        owner_id: next.id,
    })
    .await?;
    let page = props(&case, &format!("{path}/project"), &next).await;
    assert_eq!(page["review"], Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_version_says_that_its_release_needs_a_review(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let editor_of_it = user().await?;
    editor(&case.dataset, &editor_of_it, None).await?;
    let first = corrected(&case.app, &case.dataset).await?;
    let path = format!("/datasets/{}/versions/{}", case.dataset.id, first.number);
    let page = props(&case, &path, &case.owner).await;
    assert_eq!(page["versions"]["reviewed_by"], Value::Null);

    case.publish().await?;
    let next = corrected(&case.app, &case.dataset).await?;
    let path = format!("/datasets/{}/versions/{}", case.dataset.id, next.number);
    for person in [&case.owner, &editor_of_it] {
        let page = props(&case, &path, person).await;
        assert_eq!(page["versions"]["reviewed_by"], case.group.name);
        assert_eq!(page["versions"]["review"], Value::Null);
    }

    case.release(&next, &case.owner, json!({ "review": true, "review_note": "Better" }))
        .await
        .assert_valid(&[]);
    let page = props(&case, &path, &editor_of_it).await;
    assert_eq!(page["versions"]["review"]["asks"]["number"], next.number);
    let shown = listed(&case, &case.reviewer).await.remove(0);
    assert_eq!(shown["asks"], json!({ "kind": "release", "number": next.number }));
    // The page about the dataset says so too, because nothing else can be sent now.
    let page = props(&case, &format!("/datasets/{}/project", case.dataset.id), &case.owner).await;
    assert_eq!(page["review"]["asks"]["kind"], "release");
    assert_eq!(page["dataset"]["is_in_public_project"], false);
    // Only the version that opens now.
    assert_eq!(shown["versions"].as_array().map(Vec::len), Some(1));
    assert_eq!(shown["versions"][0]["number"], next.number);

    // The answer stays with the version once it is released.
    let done = json!({ "approved": true, "seen": shown["seen"], "answer": "Thanks" });
    case.decide(&waiting().await?, &case.reviewer, done)
        .await
        .assert_valid(&[]);
    let page = props(&case, &path, &editor_of_it).await;
    assert_eq!(page["versions"]["to_release"], Value::Null);
    assert_eq!(page["versions"]["review"]["answer"], "Thanks");

    // Others do not learn that someone has reviewed it.
    let page = props(&case, &format!("/datasets/{}", case.dataset.id), &user().await?).await;
    assert_eq!(page["versions"]["reviewed_by"], Value::Null);
    assert_eq!(page["versions"]["review"], Value::Null);
    assert_eq!(page["viewer"]["reviews"], false);

    Ok(())
}

#[laravel::test]
async fn a_page_past_the_last_one_leads_back(app: Application) -> laravel::Result<()> {
    let case = Case::new(app).await?;
    let page = case.app.get("/reviews?page=2").acting_as(&case.reviewer).await;
    let to = page.assert_redirect().header("location").expect("an address");
    assert!(to.contains("page=1"), "{to}");

    Ok(())
}
