//! Who may read, change and take down a map, a story or a dashboard, and which datasets each reader finds in it.
mod support;

use app::models::presentation::Content;
use app::models::{Presentation, PresentationKind, ProjectAccess, User};
use app::policies::Visitor;
use app::services::presentations;
use app::services::tokens::Holder;
use laravel::db::Condition;
use laravel::model::update;
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::assistants::token;
use support::levels::{self, DELETED, Right, UNRELEASED, UNRELEASED_IN_REVIEW, WITHDRAWN, hold_all_back, levels, open};
use support::presentations::{
    AUTHOR, KINDS, Reading, arrange, content_with, draft_by, presentation_levels, publish_in, vector_of,
};
use support::{People, comparable, dataset_of, people, project_of, user, ways_to_ask};

async fn get(app: &Application, address: &str, person: Option<&User>) -> TestResponse {
    let request = app.get(address);
    match person {
        Some(person) => request.acting_as(person).await,
        None => request.await,
    }
}

async fn matches(presentation: &Presentation, condition: Condition) -> laravel::Result<bool> {
    Presentation::query()
        .filter(Presentation::id.eq(presentation.id) & condition)
        .exists()
        .await
}

#[laravel::test]
async fn the_rights_keep_the_basic_rules(app: Application) -> laravel::Result<()> {
    let _app = app;
    let people = people().await?;
    for (situation, rights) in presentation_levels() {
        let listed: Vec<_> = rights.keys().map(String::as_str).collect();
        let mut everyone: Vec<_> = people.everyone().iter().map(|(who, _)| *who).collect();
        everyone.sort_unstable();
        assert_eq!(
            listed, everyone,
            "access-presentations.json, {situation}: list every person"
        );
        for guest in ["unverified account", "disabled account with a grant"] {
            assert_eq!(rights[guest], rights["guest"], "{situation}: {guest} counts as a guest");
        }
        for administrator in ["administrator", "another administrator"] {
            assert_eq!(
                rights[administrator], rights["stranger"],
                "{situation}: {administrator}"
            );
        }
        for (who, right) in &rights {
            assert_eq!(
                *right == Reading::Write,
                who == AUTHOR,
                "{situation}: only the author writes, not {who}"
            );
        }
    }

    Ok(())
}

/// The conditions, the pages and the list agree with `access-presentations.json`, for all three kinds.
#[laravel::test]
async fn everyone_has_exactly_the_right_that_is_listed(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    for (index, (situation, rights)) in presentation_levels().into_iter().enumerate() {
        let is_published = !["draft without a project", "taken down"].contains(&situation.as_str());
        for kind in KINDS {
            let people = people().await?;
            let made = arrange(&situation, &people, kind).await?;
            for (who, person) in people.everyone() {
                let case = format!("{who} ({situation}, {kind:?})");
                let right = rights[who];
                let visitor = Visitor::in_browser(person.cloned());
                for (condition, expected) in [
                    (
                        Presentation::visible_to(&visitor),
                        is_published && right >= Reading::See,
                    ),
                    (
                        Presentation::taken_down_by(&visitor),
                        is_published && right >= Reading::TakeDown,
                    ),
                    (Presentation::written_by(&visitor), right == Reading::Write),
                ] {
                    assert_eq!(matches(&made, condition).await?, expected, "{case}");
                }
                // The pages do not differ between the kinds in who gets them, so each situation takes one kind.
                if kind != KINDS[index % KINDS.len()] {
                    continue;
                }
                app.travel(1.minutes());

                let page = get(&app, &format!("/presentations/{}", made.id), person).await;
                if is_published && right >= Reading::See {
                    let shown = page.assert_ok().assert_inertia();
                    assert_eq!(shown.page().component, "presentations/show", "{case}");
                    assert!(page.text().contains("Rain and harvests"), "{case}");
                    assert!(!page.text().contains("Unpublished"), "{case}: the draft shows");
                } else if right == Reading::Write {
                    page.assert_redirect_to(format!("/presentations/{}/edit", made.id));
                } else {
                    page.assert_not_found();
                    assert!(!page.text().contains("Unpublished"), "{case}: the draft shows");
                }

                let draft = get(&app, &format!("/presentations/{}/edit", made.id), person).await;
                assert_eq!(draft.status() == 200, right == Reading::Write, "the draft as {case}");
                assert_eq!(
                    draft.text().contains("Unpublished"),
                    right == Reading::Write,
                    "the draft as {case}"
                );
                if visitor.account().is_some() {
                    let list = get(&app, "/presentations", person).await;
                    assert_eq!(
                        list.assert_ok().text().contains(&made.id.to_string()),
                        right == Reading::Write,
                        "the list as {case}"
                    );
                }
            }
        }
    }

    Ok(())
}

/// Someone who may not read it gets the answer of one that does not exist, however they ask.
#[laravel::test]
async fn a_hidden_one_answers_like_a_missing_one(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let made = arrange("draft of something published", &people, PresentationKind::Map).await?;
    let missing = laravel::str::uuid7();
    for headers in ways_to_ask(&app).await {
        for end in ["", "/edit", "/publish"] {
            let mut answers = Vec::new();
            for id in [made.id, missing] {
                let mut request = app.get(format!("/presentations/{id}{end}"));
                for (name, value) in &headers {
                    request = request.header(name, value);
                }
                let response = request.acting_as(people.named("stranger")).await;
                response.assert_not_found();
                answers.push(comparable(&response, &id.to_string()));
            }
            assert_eq!(answers[0], answers[1], "{end} {headers:?}");
        }
    }

    Ok(())
}

/// Something that the author has published in another project, where everyone sees it.
async fn seen_by_all(people: &People, kind: PresentationKind, content: &Value) -> laravel::Result<Presentation> {
    let author = people.named(AUTHOR);
    let mut made = draft_by(author, kind, content).await?;
    publish_in(&mut made, &project_of(author, ProjectAccess::Public).await?).await?;

    Ok(made)
}

/// For every person and every situation of a dataset, a presentation holds the parts from it exactly if that person may
/// open them, and otherwise nothing that would tell of them.
#[laravel::test]
async fn each_reader_gets_only_what_they_could_open_1(app: Application) -> laravel::Result<()> {
    readers_get_what_they_could_open(app, 0).await
}

#[laravel::test]
async fn each_reader_gets_only_what_they_could_open_2(app: Application) -> laravel::Result<()> {
    readers_get_what_they_could_open(app, 1).await
}

#[laravel::test]
async fn each_reader_gets_only_what_they_could_open_3(app: Application) -> laravel::Result<()> {
    readers_get_what_they_could_open(app, 2).await
}

async fn readers_get_what_they_could_open(app: Application, share: usize) -> laravel::Result<()> {
    let _queue = queue::fake();
    for (situation, rights) in levels().into_iter().skip(share).step_by(3) {
        let people = people().await?;
        let version = vector_of(&people.dataset).await?;
        let secret = format!("secret{}", laravel::str::random(8));
        let mut all = Vec::new();
        for kind in KINDS {
            let made = seen_by_all(&people, kind, &content_with(kind, version.id, &secret)).await?;
            all.push((kind, made));
        }
        levels::arrange(&situation, &people).await?;

        for (who, person) in people.everyone() {
            let right = rights[who];
            let reviews = who == "reviewer" && situation == UNRELEASED_IN_REVIEW;
            let opens = match situation.as_str() {
                WITHDRAWN | DELETED => false,
                UNRELEASED | UNRELEASED_IN_REVIEW => right >= Right::Edit || reviews,
                _ => right >= Right::See,
            };
            for (kind, made) in &all {
                let case = format!("{who} ({situation}, {kind:?})");
                app.travel(1.minutes());
                let page = get(&app, &format!("/presentations/{}", made.id), person).await;
                let page = page.assert_ok();
                let content = page.assert_inertia().prop("content").cloned().expect("the content");
                let count = |name: &str| content[name].as_array().map_or(0, Vec::len);
                let kept = match kind {
                    PresentationKind::Map => (1, 0, 0),
                    PresentationKind::Story => (1, 2, 0),
                    PresentationKind::Dashboard => (1, 0, 3),
                };
                let left = match kind {
                    PresentationKind::Map => (0, 0, 0),
                    PresentationKind::Story => (0, 1, 0),
                    PresentationKind::Dashboard => (0, 0, 1),
                };
                assert_eq!(
                    (count("layers"), count("sections"), count("tiles")),
                    if opens { kept } else { left },
                    "{case}"
                );
                if !opens {
                    let text = page.text();
                    for hidden in [
                        secret.clone(),
                        version.id.to_string(),
                        people.dataset.id.to_string(),
                        people.dataset.title.clone(),
                    ] {
                        assert!(!text.contains(&hidden), "{case}: the page shows {hidden}");
                    }
                    if *kind == PresentationKind::Story {
                        assert_eq!(content["sections"][0]["shown"], json!([]), "{case}");
                        assert_eq!(content["sections"][0]["steps"], json!({}), "{case}");
                    }
                }
            }
        }
        hold_all_back().await?;
    }

    Ok(())
}

/// A reader cannot tell a presentation with a hidden dataset from one that never had it.
#[laravel::test]
async fn what_is_left_out_leaves_no_trace(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = vector_of(&people.dataset).await?;
    for (kind, plain) in [
        (PresentationKind::Map, json!({})),
        (
            PresentationKind::Story,
            json!({ "sections": [{ "id": "words", "text": "It began in spring." }] }),
        ),
        (
            PresentationKind::Dashboard,
            json!({ "tiles": [{ "id": "note", "type": "text", "text": "All in tonnes." }] }),
        ),
    ] {
        let hidden: Content = serde_json::from_value(content_with(kind, version.id, "secret"))?;
        let mut plain = plain;
        plain["title"] = json!("Rain and harvests");
        plain["summary"] = json!("Two dry years.");
        let plain: Content = serde_json::from_value(plain)?;
        let guest = Visitor::in_browser(None);
        assert_eq!(
            serde_json::to_value(presentations::shown_to(&guest, hidden).await?)?,
            serde_json::to_value(plain)?,
            "{kind:?}"
        );
    }
    let _app = app;

    Ok(())
}

#[laravel::test]
async fn an_assistant_gets_what_guests_get_and_drafts_that_it_may_read(app: Application) -> laravel::Result<()> {
    let _app = app;
    let people = people().await?;
    let author = people.named(AUTHOR);
    let (its_own, other) = (
        token(author, Holder::Assistant).await?,
        token(author, Holder::Assistant).await?,
    );
    let as_assistant = |token: &laravel::auth::NewAccessToken| Visitor::with_token(author.clone(), token.token());
    let (visitor, other) = (as_assistant(&its_own), as_assistant(&other));
    let owner = people.named("project owner");
    let of_owner = Visitor::with_token(owner.clone(), token(owner, Holder::Assistant).await?.token());

    for (situation, sees) in [
        ("published in a shared project", false),
        ("published in an internal project", false),
        ("published in a public project, not for everyone", false),
        ("published in a public project", true),
    ] {
        let made = arrange(situation, &people, PresentationKind::Map).await?;
        assert_eq!(
            matches(&made, Presentation::visible_to(&visitor)).await?,
            sees,
            "{situation}"
        );
        assert!(
            !matches(&made, Presentation::written_by(&visitor)).await?,
            "{situation}"
        );
        for assistant in [&visitor, &of_owner] {
            assert!(
                !matches(&made, Presentation::taken_down_by(assistant)).await?,
                "{situation}"
            );
        }
        assert!(
            Presentation::drafted_or_404(&visitor, made.id).await.is_err(),
            "{situation}"
        );
        Presentation::query().delete().await?;
    }

    // Its user lets assistants read the draft, or it made the last change itself.
    let mut made = draft_by(author, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    update!(made {
        drafted_through: Some(its_own.token().id)
    })
    .await?;
    assert!(Presentation::drafted_or_404(&visitor, made.id).await.is_ok());
    assert!(Presentation::drafted_or_404(&other, made.id).await.is_err());
    update!(made {
        drafted_through: None::<i64>,
        open_to_assistants: true
    })
    .await?;
    assert!(Presentation::drafted_or_404(&visitor, made.id).await.is_ok());
    let someone = user().await?;
    let of_someone = Visitor::with_token(someone.clone(), token(&someone, Holder::Assistant).await?.token());
    assert!(Presentation::drafted_or_404(&of_someone, made.id).await.is_err());

    // A draft that names a dataset which it may not read is hidden as a whole.
    let mut dataset = dataset_of(author).await?;
    let version = vector_of(&dataset).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id }] });
    let mut made = draft_by(author, PresentationKind::Map, &content).await?;
    update!(made {
        open_to_assistants: true
    })
    .await?;
    assert!(Presentation::drafted_or_404(&visitor, made.id).await.is_err());
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    assert!(Presentation::drafted_or_404(&visitor, made.id).await.is_ok());

    Ok(())
}

/// Access that ends counts from the next request on.
#[laravel::test]
async fn a_dataset_that_closes_is_gone_at_once(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = vector_of(&people.dataset).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id }] });
    let made = seen_by_all(&people, PresentationKind::Map, &content).await?;
    let layers = async || {
        let page = app.get(format!("/presentations/{}", made.id)).await;
        page.assert_inertia().prop("content.layers").cloned().expect("a list")
    };

    assert_eq!(layers().await, json!([]));
    open(&people, Some(app::models::AgreedAccess::Public), None).await?;
    assert_eq!(layers().await[0]["version_id"], json!(version.id));
    hold_all_back().await?;
    assert_eq!(layers().await, json!([]));

    Ok(())
}
