//! The start page: it leads everyone to the newest public datasets, and shows nothing else.

mod support;

use app::models::{AgreedAccess, Dataset, ProjectAccess, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::levels::open;
use support::{dataset_of, people, user};

async fn listed(app: &Application, person: Option<&User>) -> Vec<String> {
    let request = app.get("/");
    let response = match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    };
    response.assert_ok();
    let page = response.assert_inertia();
    page.component("Welcome");
    page.prop("datasets")
        .and_then(Value::as_array)
        .expect("a list of datasets")
        .iter()
        .map(|item| item["title"].as_str().expect("a title").to_owned())
        .collect()
}

#[laravel::test]
async fn only_public_datasets_are_shown_to_everyone_alike(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let closed = [
        (None, None),
        (Some(AgreedAccess::Shared), Some(ProjectAccess::Public)),
        (Some(AgreedAccess::Public), Some(ProjectAccess::Shared)),
        (Some(AgreedAccess::Public), Some(ProjectAccess::Private)),
    ];
    for (agreed, project) in closed {
        open(&people, agreed, project).await?;
        for person in [None, Some(&people.owner), Some(&people.colleague)] {
            assert_eq!(
                listed(&app, person).await,
                Vec::<String>::new(),
                "{agreed:?} {project:?}"
            );
        }
    }

    open(&people, Some(AgreedAccess::Public), None).await?;
    for (who, person) in people.everyone() {
        assert_eq!(listed(&app, person).await, ["Snow depth"], "{who}");
    }

    Ok(())
}

#[laravel::test]
async fn the_newest_six_are_shown_first(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    for number in 1..=7 {
        let mut dataset = dataset_of(&owner).await?;
        update!(dataset {
            title: format!("Dataset {number}"),
            agreed_access: Some(AgreedAccess::Public),
        })
        .await?;
        app.travel(1.minutes());
    }

    assert_eq!(
        listed(&app, None).await,
        [
            "Dataset 7",
            "Dataset 6",
            "Dataset 5",
            "Dataset 4",
            "Dataset 3",
            "Dataset 2"
        ]
    );
    assert_eq!(Dataset::query().count().await?, 7);

    Ok(())
}
