//! A story as its readers get it: its sections in the order of their author, with nothing of a dataset that the reader
//! may not open, and nothing that says so.
mod support;

use app::models::{AgreedAccess, PresentationKind, ProjectAccess};
use laravel::model::update;
use laravel::testing::prelude::*;
use support::presentations::{case, publish, save, vector_of};
use support::{dataset_of, project_of, user};

#[laravel::test]
async fn a_reader_gets_the_sections_in_order_without_what_is_closed(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let mut open = it.dataset.clone();
    update!(open {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await?;
    let closed = vector_of(&dataset_of(&it.author).await?).await?;
    let project = project_of(&it.author, ProjectAccess::Public).await?;
    let chart = |id: &str, version| json!({ "id": id, "version_id": version, "question": { "layer": 1 } });
    let content = json!({
        "title": "Two dry years",
        "layers": [{ "id": "open", "version_id": it.version.id }, { "id": "closed", "version_id": closed.id }],
        "sections": [
            { "id": "a", "text": "Spring", "shown": ["open", "closed"], "steps": { "closed": 0 } },
            { "id": "b", "chart": chart("c1", closed.id) },
            { "id": "c", "text": "Summer", "chart": chart("c2", closed.id) },
            { "id": "d", "chart": chart("c3", it.version.id) },
        ],
    });
    save(&app, &it.made, &it.author, 0, &content).await.assert_ok();
    publish(&app, &it.made, &it.author, project.id, 1)
        .await
        .assert_valid(&[]);
    let reader = user().await?;
    let page = app
        .get(format!("/presentations/{}", it.made.id))
        .acting_as(&reader)
        .await;
    page.assert_ok();
    let read = page.assert_inertia().prop("content").cloned().expect("the content");
    let sections = read["sections"].as_array().expect("a list of sections");
    // The one that held only a closed chart is gone, and no place is left for it.
    let texts: Vec<_> = sections.iter().map(|section| section["text"].clone()).collect();
    assert_eq!(texts, [json!("Spring"), json!("Summer"), json!("")]);
    let layer = read["layers"][0]["id"].clone();
    assert_eq!(sections[0]["shown"], json!([layer]));
    assert_eq!(sections[0]["steps"], json!({}));
    assert!(sections[1]["chart"].is_null());
    assert!(!sections[2]["chart"].is_null());
    assert!(!page.text().contains(&closed.id.to_string()));

    Ok(())
}
