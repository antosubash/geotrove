//! Asks for access to a dataset and answers, as the pages do.

use super::levels::offer_to_find;
use super::{dataset_of, user, version_of};
use app::mail::{AccessAnsweredEmail, AccessRequestedEmail};
use app::models::{AccessRequest, Dataset, User};
use laravel::mail::MailFake;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;

/// Someone who does not see the dataset, its owner, and the dataset that everyone may find.
pub async fn offered() -> laravel::Result<(User, User, Dataset)> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    version_of(&dataset).await?;
    offer_to_find(&dataset).await?;

    Ok((user().await?, owner, dataset))
}

pub async fn write_terms(dataset: &Dataset, terms: &str) -> laravel::Result<()> {
    let mut dataset = Dataset::find_or_fail(dataset.id).await?;
    update!(dataset {
        terms: Some(terms.to_owned())
    })
    .await
}

pub fn ask_with(app: &Application, person: &User, dataset: &Dataset, form: Value) -> TestRequest {
    app.post(format!("/datasets/{}/access-requests", dataset.id))
        .json(form)
        .acting_as(person)
}

pub fn ask(app: &Application, person: &User, dataset: &Dataset) -> TestRequest {
    ask_with(app, person, dataset, json!({ "reason": "For my thesis" }))
}

pub async fn only() -> laravel::Result<AccessRequest> {
    let mut all = AccessRequest::query().get().await?;
    assert_eq!(all.len(), 1);

    Ok(all.remove(0))
}

pub fn answer(app: &Application, owner: &User, request: Uuid, form: Value) -> TestRequest {
    app.post(format!("/access-requests/{request}/decision"))
        .json(form)
        .acting_as(owner)
}

pub async fn status_for(app: &Application, person: &User, dataset: &Dataset) -> TestResponse {
    app.get(format!("/datasets/{}", dataset.id)).acting_as(person).await
}

/// What the page of a dataset says about asking, to someone who can only find it.
pub async fn asking(app: &Application, person: &User, dataset: &Dataset) -> Value {
    let page = status_for(app, person, dataset).await;
    page.assert_inertia().component("datasets/found").page().props["asking"].clone()
}

/// One of the lists of a person.
pub async fn listed(app: &Application, person: &User, view: &str) -> Vec<Value> {
    let page = app.get(format!("/access-requests?view={view}")).acting_as(person).await;
    let props = page
        .assert_inertia()
        .component("access-requests/index")
        .page()
        .props
        .clone();
    assert_eq!(props["view"], view);
    if view == "waiting" {
        // The number in the menu is counted in another way.
        assert_eq!(props["requests_waiting"], props["requests"]["total"]);
    }
    props["requests"]["data"].as_array().expect("a list").clone()
}

pub fn times(mail: &MailFake) -> (usize, usize) {
    (
        mail.sent::<AccessRequestedEmail>().len(),
        mail.sent::<AccessAnsweredEmail>().len(),
    )
}
