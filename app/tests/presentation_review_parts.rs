//! Everyone gets only those parts of a map, a story or a dashboard that its reviewer has seen, also when a dataset opens
//! later. `presentation_reviews.rs` tests the review itself.
mod support;

use app::models::{Image, PresentationKind, ProjectAccess, Review, Role, User};
use app::policies::Visitor;
use app::services::presentations;
use app::services::tokens::Holder;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::assistants::token;
use support::photos::{archive_of, check, photo};
use support::presentation_reviewing::{Case, open_to_everyone};
use support::presentations::{KINDS, content_with, now, vector_of};
use support::{dataset_of, member, project_of, user, vector};

/// Everything that a part can be in: the reviewer saw none of it, because its dataset was closed.
#[laravel::test]
async fn a_dataset_that_opens_later_adds_nothing_for_everyone(app: Application) -> laravel::Result<()> {
    let app = &app;
    for kind in KINDS {
        let author = user().await?;
        let (open, closed) = (dataset_of(&author).await?, dataset_of(&author).await?);
        open_to_everyone(&open).await?;
        let (shown, hidden) = (vector_of(&open).await?, vector_of(&closed).await?);
        let (mut content, more) = (
            content_with(kind, shown.id, "open"),
            content_with(kind, hidden.id, "closed"),
        );
        for list in ["layers", "sections", "tiles"] {
            if let Some(more) = more[list].as_array() {
                let parts = content[list].as_array_mut().expect("the same lists");
                // The words and the map are there already.
                parts.extend(
                    more.iter()
                        .filter(|part| part["text"].is_null() && part["type"] != "map")
                        .cloned(),
                );
            }
        }
        // One that names a layer of each, and words beside a chart that is closed.
        if kind == PresentationKind::Story {
            content["sections"][0]["shown"] = json!(["layer-open", "layer-closed"]);
            content["sections"][0]["steps"] = json!({ "layer-closed": 0 });
            let mut both = more["sections"][1].clone();
            both["id"] = json!("both");
            both["chart"]["id"] = json!("chart-closed");
            both["text"] = json!("Look at the chart.");
            content["sections"].as_array_mut().expect("a list").push(both);
        }

        // The one list of a dashboard comes from the closed dataset too.
        if kind == PresentationKind::Dashboard {
            content["choice"] = more["choice"].clone();
        }

        let case = Case::new(app.clone(), kind, &content).await?;
        let mut made = now(&case.made).await?;
        let project = project_of(&author, ProjectAccess::Public).await?;
        update!(made { author_id: author.id }).await?;
        let case = Case {
            author,
            project,
            ..case
        };
        let reader = user().await?;
        member(&case.project, &reader, Role::Viewer, None).await?;

        case.publish_approved().await?;
        let approved = case.read_by(None).await.expect("it is public");
        assert!(!approved.to_string().contains("closed"), "{kind:?}: {approved}");
        assert!(approved.to_string().contains("layer-open"), "{kind:?}: {approved}");

        open_to_everyone(&closed).await?;
        for person in [None, Some(&user().await?), Some(&case.reviewer)] {
            assert_eq!(case.read_by(person).await.as_ref(), Some(&approved), "{kind:?}");
        }
        // An assistant gets what guests get, also that of the author.
        let its = token(&case.author, Holder::Assistant).await?;
        let assistant = Visitor::with_token(case.author.clone(), its.token());
        let shown = presentations::shown_to(&assistant, &now(&case.made).await?).await?;
        assert_eq!(serde_json::to_value(shown)?, approved, "{kind:?}");
        for person in [&reader, &case.author] {
            let whole = case.read_by(Some(person)).await.expect("it is theirs to read");
            assert_eq!(whole["layers"].as_array().map(Vec::len), Some(2), "{kind:?}: {whole}");
            assert_eq!(
                whole["choice"].is_object(),
                kind == PresentationKind::Dashboard,
                "{kind:?}"
            );
            if kind != PresentationKind::Map {
                assert!(whole.to_string().contains("section-closed") || whole.to_string().contains("tile-closed"));
            }
        }
        Review::query().delete().await?;
    }

    Ok(())
}

/// An empty list of parts is not the same as none.
#[laravel::test]
async fn a_map_whose_layers_were_all_hidden_stays_empty(app: Application) -> laravel::Result<()> {
    for kind in KINDS {
        let case = Case::new(app.clone(), kind, &json!({ "title": "Rain" })).await?;
        let dataset = dataset_of(&case.author).await?;
        let version = vector_of(&dataset).await?;
        let mut made = now(&case.made).await?;
        let mut content = content_with(kind, version.id, "closed");
        // Nothing but parts from the dataset.
        for list in ["sections", "tiles"] {
            if let Some(parts) = content.get_mut(list).and_then(Value::as_array_mut) {
                parts.retain(|part| part["text"].is_null());
            }
        }
        update!(made { draft: content }).await?;
        case.publish_approved().await?;
        assert_eq!(now(&case.made).await?.reviewed_parts, Some(json!([])), "{kind:?}");
        let empty = case.read_by(None).await.expect("it is public");

        open_to_everyone(&dataset).await?;
        assert_eq!(case.read_by(None).await, Some(empty), "{kind:?}");
        let theirs = case.read_by(Some(&case.author)).await.expect("it is theirs");
        assert_eq!(theirs["layers"].as_array().map(Vec::len), Some(1), "{kind:?}");
        Review::query().delete().await?;
    }

    Ok(())
}

/// The numbers of a chart follow the same rule, and its reviewer gets those of the draft.
#[laravel::test]
async fn charts_answer_only_for_what_was_seen(app: Application) -> laravel::Result<()> {
    let case = Case::new(app, PresentationKind::Dashboard, &json!({ "title": "Cities" })).await?;
    let (open, closed) = (dataset_of(&case.author).await?, dataset_of(&case.author).await?);
    open_to_everyone(&open).await?;
    let (_dir, file) = vector::cities();
    let question = json!({ "group_by": ["country"], "summaries": [{ "of": "sum", "column": "people" }] });
    let mut tiles = Vec::new();
    for (name, dataset) in [("open", &open), ("closed", &closed)] {
        let version = vector::vector_version(&case.app, dataset, &file).await?;
        tiles.push(json!({ "id": format!("tile-{name}"), "type": "bars", "chart":
            { "id": name, "version_id": version.id, "question": question } }));
    }
    let mut made = now(&case.made).await?;
    update!(made {
        draft: json!({ "title": "Cities", "tiles": tiles })
    })
    .await?;
    let review = case.send().await?;
    let chart = async |address: String, person: Option<&User>| {
        let request = case.app.get(address);
        let answer = match person {
            Some(person) => request.acting_as(person).await,
            None => request.await,
        };
        answer.status().as_u16()
    };
    let of_draft = |part: &str| format!("/reviews/{}/charts/{part}", review.id);
    let published = |part: &str| format!("/presentations/{}/charts/{part}", case.made.id);

    assert_eq!(chart(of_draft("open"), Some(&case.reviewer)).await, 200);
    assert_eq!(chart(of_draft("closed"), Some(&case.reviewer)).await, 404);
    for person in [None, Some(&case.author), Some(&user().await?)] {
        assert_eq!(chart(of_draft("open"), person).await, 404);
    }
    case.approve(&review).await.assert_valid(&[]);
    assert_eq!(chart(of_draft("open"), Some(&case.reviewer)).await, 404);

    open_to_everyone(&closed).await?;
    assert_eq!(chart(published("open"), None).await, 200);
    assert_eq!(chart(published("closed"), None).await, 404);
    assert_eq!(chart(published("closed"), Some(&case.author)).await, 200);

    Ok(())
}

/// Photos too, whose collection opens after the review.
#[laravel::test]
async fn a_collection_that_opens_later_adds_no_photo_for_everyone(app: Application) -> laravel::Result<()> {
    let case = Case::new(app, PresentationKind::Story, &json!({ "title": "Harvest" })).await?;
    let (open, closed) = (dataset_of(&case.author).await?, dataset_of(&case.author).await?);
    let mut sections = Vec::new();
    let mut images: Vec<Image> = Vec::new();
    for (name, dataset) in [("open", &open), ("closed", &closed)] {
        let image = photo(&archive_of(dataset).await?, "harvest.jpg", None).await?;
        check(&image).await?;
        // With words, so that the section stays without its photo.
        sections.push(json!({ "id": format!("section-{name}"), "text": "In June.",
            "photo": { "id": format!("photo-{name}"), "image_id": image.id, "description": "Stubble" } }));
        images.push(image);
    }
    open_to_everyone(&open).await?;
    let mut made = now(&case.made).await?;
    update!(made {
        draft: json!({ "title": "Harvest", "sections": sections })
    })
    .await?;

    let review = case.send().await?;
    let page = case.page(&review, &case.reviewer).await;
    let about = page
        .assert_ok()
        .assert_inertia()
        .prop("photos")
        .cloned()
        .expect("the photos");
    let named: Vec<_> = about.as_object().expect("by photo").keys().cloned().collect();
    assert_eq!(named, [images[0].id.to_string()]);
    assert!(!page.text().contains(&images[1].id.to_string()));
    case.approve(&review).await.assert_valid(&[]);
    let approved = case.read_by(None).await.expect("it is public");
    assert!(approved.to_string().contains("photo-open"), "{approved}");
    assert!(!approved.to_string().contains("photo-closed"), "{approved}");

    open_to_everyone(&closed).await?;
    assert_eq!(case.read_by(None).await, Some(approved));
    let whole = case.read_by(Some(&case.author)).await.expect("it is theirs");
    assert!(whole.to_string().contains("photo-closed"), "{whole}");

    Ok(())
}
