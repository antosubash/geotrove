//! Datasets that a person marks, to find them again.

mod support;

use app::models::{Favourite, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::{People, people};

async fn props(app: &Application, person: &User, url: &str) -> Value {
    let page = app.get(url).acting_as(person).await;
    Value::Object(page.assert_inertia().page().props.clone())
}

fn titles(list: &Value) -> Vec<&str> {
    let list = list.as_array().expect("a list");
    list.iter().map(|dataset| dataset["title"].as_str().unwrap()).collect()
}

#[laravel::test]
async fn a_marked_dataset_is_found_again_by_that_person_only(app: Application) -> laravel::Result<()> {
    let People {
        dataset,
        owner,
        colleague,
        ..
    } = &people().await?;
    let url = format!("/datasets/{}", dataset.id);
    let mark = format!("{url}/favourite");

    assert_eq!(props(&app, colleague, &url).await["viewer"]["is_favourite"], false);
    // Marking twice is one mark.
    app.put(&mark).acting_as(colleague).await.assert_status(302);
    app.put(&mark).acting_as(colleague).await.assert_status(302);

    assert_eq!(props(&app, colleague, &url).await["viewer"]["is_favourite"], true);
    let list = props(&app, colleague, "/datasets").await;
    assert_eq!(titles(&list["favourites"]), [dataset.title.as_str()]);
    assert_eq!(props(&app, owner, &url).await["viewer"]["is_favourite"], false);
    assert!(titles(&props(&app, owner, "/datasets").await["favourites"]).is_empty());

    app.delete(&mark).acting_as(colleague).await.assert_status(302);
    assert_eq!(props(&app, colleague, &url).await["viewer"]["is_favourite"], false);
    Ok(())
}

#[laravel::test]
async fn a_favourite_that_can_no_longer_be_seen_is_left_out(app: Application) -> laravel::Result<()> {
    let People { dataset, .. } = &people().await?;
    let stranger = &support::user().await?;
    laravel::model::create!(Favourite {
        user_id: stranger.id,
        dataset_id: dataset.id,
    })
    .await?;

    let list = props(&app, stranger, "/datasets").await;
    assert!(titles(&list["favourites"]).is_empty());
    assert!(!list.to_string().contains(&dataset.title));
    Ok(())
}

#[laravel::test]
async fn an_unconfirmed_account_marks_nothing(app: Application) -> laravel::Result<()> {
    let People { dataset, colleague, .. } = &people().await?;
    let mut colleague = colleague.clone();
    update!(colleague {
        email_verified_at: None
    })
    .await?;

    app.put(format!("/datasets/{}/favourite", dataset.id))
        .acting_as(&colleague)
        .await
        .assert_not_found();
    assert!(Favourite::query().get().await?.is_empty());
    Ok(())
}
