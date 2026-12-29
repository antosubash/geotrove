//! Someone else looks at a map, a story or a dashboard before everyone gets it, while the setting `reviewers` names a
//! group. `reviews.rs` tests the same for datasets.
mod support;

use app::models::{
    AgreedAccess, Dataset, Group, Presentation, PresentationKind, Project, ProjectAccess, Review, Role, User,
};
use app::policies::Visitor;
use app::services::tokens::{self, Holder};
use app::services::{accounts, deletions, presentations, projects, reviews};
use app::settings;
use laravel::feature;
use laravel::model::update;
use laravel::queue;
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::presentations::{
    AUTHOR, KINDS, arrange, content_with, draft_by, now, publish, publish_in, save, vector_of,
};
use support::reviewing::{review_by, waiting};
use support::{administrator, comparable, dataset_of, group_of, join, member, people, project_of, user, vector};

/// A story of someone who has a public project, and someone else in the group that reviews.
struct Case {
    app: Application,
    author: User,
    reviewer: User,
    group: Group,
    project: Project,
    made: Presentation,
}

impl Case {
    async fn new(app: Application, kind: PresentationKind, content: &Value) -> laravel::Result<Self> {
        let (author, reviewer) = (user().await?, user().await?);
        let group = group_of(&[&reviewer]).await?;
        review_by(&group.name).await?;

        Ok(Self {
            app,
            project: project_of(&author, ProjectAccess::Public).await?,
            made: draft_by(&author, kind, content).await?,
            author,
            reviewer,
            group,
        })
    }

    async fn story(app: Application) -> laravel::Result<Self> {
        Self::new(app, PresentationKind::Story, &story("Rain")).await
    }

    async fn publish_with(&self, project: &Project, more: Value) -> laravel::Result<TestResponse> {
        let revision = now(&self.made).await?.revision;
        let mut form = json!({ "project": project.id, "revision": revision, "confirmed": true });
        for (name, value) in more.as_object().expect("fields") {
            form[name] = value.clone();
        }

        Ok(self
            .app
            .post(format!("/presentations/{}/publish", self.made.id))
            .json(form)
            .acting_as(&self.author)
            .await)
    }

    async fn send(&self) -> laravel::Result<Review> {
        let answer = self.publish_with(&self.project, json!({ "review": true })).await?;
        answer.assert_valid(&[]);
        waiting().await
    }

    async fn save(&self, content: &Value) -> laravel::Result<()> {
        let revision = now(&self.made).await?.revision;
        save(&self.app, &self.made, &self.author, revision, content)
            .await
            .assert_ok();

        Ok(())
    }

    async fn page(&self, review: &Review, person: &User) -> TestResponse {
        self.app.get(format!("/reviews/{}", review.id)).acting_as(person).await
    }

    async fn decide(&self, review: &Review, person: &User, form: Value) -> TestResponse {
        self.app
            .post(format!("/reviews/{}/decision", review.id))
            .json(form)
            .acting_as(person)
            .await
    }

    /// Looks at the page and approves what it shows.
    async fn approve(&self, review: &Review) -> TestResponse {
        let page = self.page(review, &self.reviewer).await;
        let seen = page.assert_ok().assert_inertia().prop("review.seen").cloned();
        self.decide(review, &self.reviewer, json!({ "approved": true, "seen": seen }))
            .await
    }

    async fn publish_approved(&self) -> laravel::Result<()> {
        let review = self.send().await?;
        self.approve(&review).await.assert_valid(&[]);

        Ok(())
    }

    /// What this person gets of what is published, or nothing.
    async fn read_by(&self, person: Option<&User>) -> Option<Value> {
        let page = self.app.get(format!("/presentations/{}", self.made.id));
        let page = match person {
            Some(person) => page.acting_as(person).await,
            None => page.await,
        };
        if page.status() != 200 {
            return None;
        }

        page.assert_inertia().prop("content").cloned()
    }

    async fn title_for(&self, person: Option<&User>) -> Option<Value> {
        self.read_by(person).await.map(|content| content["title"].clone())
    }

    async fn is_waiting(&self) -> laravel::Result<bool> {
        Review::query().filter(Review::waiting()).exists().await
    }
}

fn story(title: &str) -> Value {
    json!({ "title": title, "sections": [{ "id": "words", "text": "It began in spring." }] })
}

async fn open_to_everyone(dataset: &Dataset) -> laravel::Result<()> {
    let mut dataset = Dataset::find_or_fail(dataset.id).await?;
    update!(dataset {
        agreed_access: Some(AgreedAccess::Public)
    })
    .await
}

#[laravel::test]
async fn a_story_reaches_everyone_only_after_someone_else_has_read_it(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    // The author has to send it knowingly.
    case.publish_with(&case.project, json!({}))
        .await?
        .assert_invalid(&["review"]);
    assert!(!case.is_waiting().await?);

    let sent = case
        .publish_with(
            &case.project,
            json!({ "review": true, "review_note": "From the field trip" }),
        )
        .await?;
    sent.assert_redirect_to(format!("/presentations/{}/edit", case.made.id));
    let review = waiting().await?;
    assert_eq!(review.note.as_deref(), Some("From the field trip"));
    assert!(now(&case.made).await?.published.is_none());
    for person in [None, Some(&case.reviewer)] {
        assert!(case.read_by(person).await.is_none());
    }
    // One at a time.
    case.publish_with(&case.project, json!({ "review": true }))
        .await?
        .assert_invalid(&["review"]);

    let page = case.page(&review, &case.reviewer).await;
    page.assert_ok()
        .assert_inertia()
        .equals("content.title", "Rain")
        .equals("content.sections.0.text", "It began in spring.")
        .equals("review.owner", case.author.name.as_str())
        .equals("review.note", "From the field trip")
        .equals("review.asks.project", case.project.name.as_str())
        .equals("review.has_changed", false);
    case.approve(&review).await.assert_redirect_to("/reviews");
    assert_eq!(case.title_for(None).await, Some(json!("Rain")));
    let stored = now(&case.made).await?;
    assert!(stored.for_everyone && stored.reviewed_at.is_some());
    // The reviewer has nothing left to see or to decide.
    case.page(&review, &case.reviewer).await.assert_not_found();

    // Readers keep it until the next one is approved.
    case.save(&story("Snow")).await?;
    let review = case.send().await?;
    assert_eq!(case.title_for(None).await, Some(json!("Rain")));
    case.approve(&review).await.assert_valid(&[]);
    assert_eq!(case.title_for(None).await, Some(json!("Snow")));

    Ok(())
}

#[laravel::test]
async fn a_refusal_changes_nothing_and_its_author_reads_why(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    case.publish_approved().await?;
    case.save(&story("Snow")).await?;
    let review = case.send().await?;
    case.decide(&review, &case.reviewer, json!({ "approved": false }))
        .await
        .assert_invalid(&["answer"]);
    let no = json!({ "approved": false, "answer": "It names people" });
    case.decide(&review, &case.reviewer, no).await.assert_valid(&[]);

    assert_eq!(case.title_for(None).await, Some(json!("Rain")));
    assert_eq!(now(&case.made).await?.draft["title"], "Snow");
    for end in ["edit", "publish"] {
        let page = case.app.get(format!("/presentations/{}/{end}", case.made.id));
        page.acting_as(&case.author)
            .await
            .assert_inertia()
            .equals("review.approved", false)
            .equals("review.answer", "It names people")
            .equals("review.decided_by", case.reviewer.name.as_str());
    }
    // The first decision counts.
    case.decide(&review, &case.reviewer, json!({ "approved": true }))
        .await
        .assert_not_found();

    Ok(())
}

/// The list names what waits, and the number in the menu counts it.
#[laravel::test]
async fn the_list_of_a_reviewer_names_it(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    let review = case.send().await?;
    let page = case.app.get("/reviews").acting_as(&case.reviewer).await;
    page.assert_inertia()
        .equals("reviews_waiting", 1)
        .equals("reviews.total", 1)
        .equals("reviews.data.0.id", review.id.to_string())
        .equals("reviews.data.0.presentation.title", "Rain")
        .equals("reviews.data.0.presentation.kind", "story")
        .equals("reviews.data.0.owner", case.author.name.as_str());
    let page = case.app.get("/reviews").acting_as(&case.author).await;
    page.assert_inertia()
        .equals("reviews_waiting", 0)
        .equals("reviews.total", 0);

    Ok(())
}

/// Not the page, not a project that opens later, and not something from before the setting.
#[laravel::test]
async fn nothing_goes_around_the_review(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    let shared = project_of(&case.author, ProjectAccess::Shared).await?;
    let mut before = draft_by(&case.author, PresentationKind::Map, &json!({ "title": "Before" })).await?;
    publish_in(&mut before, &shared).await?;
    // Published where not everyone comes, it needs nobody.
    case.publish_with(&shared, json!({})).await?.assert_valid(&[]);
    let stored = now(&case.made).await?;
    assert_eq!((stored.project_id, stored.for_everyone), (Some(shared.id), false));

    projects::change(&shared, shared.name.clone(), ProjectAccess::Public).await?;
    for made in [&before, &case.made] {
        assert!(!now(made).await?.for_everyone);
        let page = case.app.get(format!("/presentations/{}", made.id)).await;
        page.assert_not_found();
    }
    // The members have it, and its author reads what is missing.
    let page = case.app.get(format!("/presentations/{}", case.made.id));
    page.acting_as(&case.author)
        .await
        .assert_inertia()
        .equals("waits_for_everyone", true);

    // What everyone could see when the setting was turned on stays.
    let mut old = draft_by(&case.author, PresentationKind::Map, &json!({ "title": "Old" })).await?;
    publish_in(&mut old, &case.project).await?;
    let project = Project::find_or_fail(case.project.id).await?;
    projects::change(&project, "New name".to_owned(), ProjectAccess::Public).await?;
    case.app.get(format!("/presentations/{}", old.id)).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_approval_stays_with_what_was_approved(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    case.publish_approved().await?;
    let set = async |access| {
        let project = Project::find_or_fail(case.project.id).await?;
        projects::change(&project, project.name.clone(), access).await
    };

    // The same thing in the same project can close and open again.
    set(ProjectAccess::Shared).await?;
    assert!(case.read_by(None).await.is_none());
    set(ProjectAccess::Public).await?;
    assert!(case.read_by(None).await.is_some());

    // What is published there without a review is something else.
    set(ProjectAccess::Shared).await?;
    case.save(&story("Snow")).await?;
    case.publish_with(&case.project, json!({})).await?.assert_valid(&[]);
    let stored = now(&case.made).await?;
    assert!(!stored.for_everyone && stored.reviewed_at.is_none() && stored.reviewed_parts.is_none());
    set(ProjectAccess::Public).await?;
    assert!(case.read_by(None).await.is_none());

    // The same for what was published while nobody reviewed.
    case.publish_approved().await?;
    feature::deactivate(settings::reviewers).await?;
    case.publish_with(&case.project, json!({})).await?.assert_valid(&[]);
    assert!(now(&case.made).await?.reviewed_at.is_none());
    review_by(&case.group.name).await?;
    assert!(case.read_by(None).await.is_some());
    set(ProjectAccess::Shared).await?;
    set(ProjectAccess::Public).await?;
    assert!(case.read_by(None).await.is_none());

    Ok(())
}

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
        for person in [&reader, &case.author] {
            let whole = case.read_by(Some(person)).await.expect("it is theirs to read");
            assert_eq!(whole["layers"].as_array().map(Vec::len), Some(2), "{kind:?}: {whole}");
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

#[laravel::test]
async fn only_what_the_reviewer_saw_can_be_approved(app: Application) -> laravel::Result<()> {
    let case = Case::new(app, PresentationKind::Map, &json!({ "title": "Rain" })).await?;
    let dataset = dataset_of(&case.author).await?;
    let version = vector_of(&dataset).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id, "title": "Wells" }] });
    case.save(&content).await?;
    let review = case.send().await?;
    let seen = async || {
        let page = case.page(&review, &case.reviewer).await;
        page.assert_inertia().prop("review").cloned().expect("a review")
    };
    let first = seen().await;
    open_to_everyone(&dataset).await?;
    let old = json!({ "approved": true, "seen": first["seen"] });
    case.decide(&review, &case.reviewer, old)
        .await
        .assert_invalid(&["seen"]);
    case.decide(&review, &case.reviewer, json!({ "approved": true }))
        .await
        .assert_invalid(&["seen"]);
    assert!(case.read_by(None).await.is_none());
    assert_eq!(seen().await["has_changed"], true);

    // Its author lost the project in the meantime.
    let mut project = Project::find_or_fail(case.project.id).await?;
    update!(project {
        owner_id: user().await?.id
    })
    .await?;
    case.approve(&review).await.assert_invalid(&["seen"]);
    assert!(case.is_waiting().await?);
    update!(project {
        owner_id: case.author.id
    })
    .await?;
    case.approve(&review).await.assert_valid(&[]);
    let shown = case.read_by(None).await.expect("it is public");
    assert_eq!(shown["layers"][0]["title"], "Wells");

    Ok(())
}

#[laravel::test]
async fn whatever_changes_what_was_sent_ends_the_review(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let case = Case::story(app).await?;
    let gone = async |why: &str| -> laravel::Result<()> {
        assert!(!case.is_waiting().await?, "{why}");
        Ok(())
    };

    let review = case.send().await?;
    case.save(&story("Snow")).await?;
    gone("a change of the draft").await?;
    case.page(&review, &case.reviewer).await.assert_not_found();

    let review = case.send().await?;
    let take_back = |person: &User| case.app.delete(format!("/reviews/{}", review.id)).acting_as(person);
    take_back(&case.reviewer).await.assert_not_found();
    take_back(&case.author).await.assert_valid(&[]);
    gone("its author takes it back").await?;

    let shared = project_of(&case.author, ProjectAccess::Shared).await?;
    case.send().await?;
    case.publish_with(&shared, json!({})).await?.assert_valid(&[]);
    gone("it is published elsewhere").await?;

    case.send().await?;
    presentations::take_down(&Visitor::in_browser(Some(case.author.clone())), case.made.id).await?;
    gone("it is taken down").await?;

    case.send().await?;
    let project = Project::find_or_fail(case.project.id).await?;
    projects::change(&project, project.name.clone(), ProjectAccess::Internal).await?;
    gone("the project closes").await?;
    let project = Project::find_or_fail(case.project.id).await?;
    projects::change(&project, project.name.clone(), ProjectAccess::Public).await?;

    // A dataset in it is deleted.
    let dataset = dataset_of(&case.author).await?;
    let version = vector_of(&dataset).await?;
    case.save(&json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id }] }))
        .await?;
    case.send().await?;
    deletions::delete(&dataset).await?;
    gone("a dataset in it is deleted").await?;

    // Nobody reviews, so it is published at once.
    case.send().await?;
    feature::deactivate(settings::reviewers).await?;
    case.publish_with(&case.project, json!({})).await?.assert_valid(&[]);
    gone("nobody has to review any more").await?;
    review_by(&case.group.name).await?;

    case.send().await?;
    projects::delete(&case.project).await?;
    gone("the project is deleted").await?;

    Ok(())
}

#[laravel::test]
async fn it_goes_with_its_author(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let case = Case::story(app).await?;
    let (owner, someone) = (user().await?, user().await?);
    let project = project_of(&owner, ProjectAccess::Public).await?;
    member(&project, &someone, Role::Contributor, None).await?;
    let mut made = draft_by(&someone, PresentationKind::Story, &story("Rain")).await?;
    let send = async |made: &Presentation| {
        let form = json!({ "project": project.id, "revision": made.revision, "confirmed": true, "review": true });
        let answer = case.app.post(format!("/presentations/{}/publish", made.id)).json(form);
        answer.acting_as(&someone).await.assert_valid(&[]);
        waiting().await
    };
    // A disabled author can do nothing, so nothing is done for them.
    let review = send(&made).await?;
    accounts::disable(&someone).await?;
    case.approve(&review).await.assert_invalid(&["seen"]);
    accounts::enable(&someone).await?;
    reviews::end_for_presentation(made.id).await?;

    publish_in(&mut made, &project).await?;
    send(&made).await?;
    assert!(accounts::close(&someone).await?);
    assert!(!case.is_waiting().await?);
    assert_eq!(now(&made).await?.author_id, owner.id);

    Ok(())
}

#[laravel::test]
async fn nobody_reviews_their_own_and_no_administrator_reviews(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    let admin = administrator().await?;
    for person in [&case.author, &admin] {
        join(&case.group, person).await?;
    }
    let review = case.send().await?;
    let seen = case.page(&review, &case.reviewer).await;
    let seen = seen.assert_inertia().prop("review.seen").cloned();
    let missing = laravel::str::uuid7();
    for person in [&case.author, &admin, &user().await?] {
        for approved in [true, false] {
            let form = json!({ "approved": approved, "seen": seen, "answer": "Fine" });
            case.decide(&review, person, form).await.assert_not_found();
        }
        // Like one that does not exist.
        let hidden = case.page(&review, person).await;
        let none = case.app.get(format!("/reviews/{missing}")).acting_as(person).await;
        assert_eq!(
            comparable(&hidden, &review.id.to_string()),
            comparable(&none, &missing.to_string())
        );
    }
    for holder in [Holder::Script, Holder::Assistant] {
        let token = tokens::issue(&case.reviewer, "Mine", holder, true, 30).await?;
        let visitor = Visitor::with_token(case.reviewer.clone(), token.token());
        let theirs = Review::id.eq(review.id) & Review::waits_for(&visitor);
        assert!(!Review::query().filter(theirs).exists().await?);
    }

    // Without the one who may, there is nobody to send it to.
    reviews::end_for_presentation(case.made.id).await?;
    app::models::GroupMember::query()
        .filter(app::models::GroupMember::user_id.eq(case.reviewer.id))
        .delete()
        .await?;
    case.publish_with(&case.project, json!({ "review": true }))
        .await?
        .assert_invalid(&["review"]);
    case.group.clone().delete().await?;
    case.publish_with(&case.project, json!({ "review": true }))
        .await?
        .assert_invalid(&["review"]);
    assert!(now(&case.made).await?.published.is_none());

    Ok(())
}

/// Of all people, only the reviewer gets the draft, and only while it waits. The pages of the presentation stay closed.
#[laravel::test]
async fn a_draft_that_waits_is_seen_only_by_its_reviewers(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    review_by(&people.reviewers.name).await?;
    let made = arrange("draft without a project", &people, PresentationKind::Map).await?;
    let author = people.named(AUTHOR);
    let project = project_of(author, ProjectAccess::Public).await?;
    app.post(format!("/presentations/{}/publish", made.id))
        .json(json!({ "project": project.id, "revision": 0, "confirmed": true, "review": true }))
        .acting_as(author)
        .await
        .assert_valid(&[]);
    let review = waiting().await?;
    for (who, person) in people.everyone() {
        let get = async |address: String| {
            let request = app.get(address);
            match person {
                Some(person) => request.acting_as(person).await.status(),
                None => request.await.status(),
            }
        };
        let expected = |sees: bool| if sees { 200 } else { 404 };
        // The owner and the editor of the dataset of `people` are in the group too, and it is not theirs.
        let reviews = ["reviewer", "owner", "editor"].contains(&who);
        assert_eq!(get(format!("/reviews/{}", review.id)).await, expected(reviews), "{who}");
        assert_eq!(
            get(format!("/presentations/{}/edit", made.id)).await,
            expected(who == AUTHOR),
            "{who}"
        );
        if who != AUTHOR {
            assert_eq!(get(format!("/presentations/{}", made.id)).await, 404, "{who}");
        }
    }

    Ok(())
}

/// Two who decide at the same moment make one decision: the second finds nothing that waits.
#[laravel::test]
async fn the_second_decision_comes_too_late(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    let other = user().await?;
    join(&case.group, &other).await?;
    let review = case.send().await?;
    let seen = case.page(&review, &other).await;
    let seen = seen.assert_inertia().prop("review.seen").cloned();
    // Both have passed the first check of their requests.
    case.approve(&review).await.assert_valid(&[]);
    let decision = serde_json::from_value(json!({ "approved": true, "seen": seen }))?;
    let late = reviews::decide(&Visitor::in_browser(Some(other)), &review, decision).await;
    assert!(late.is_err_and(|error| error.status() == 404));
    let decided = Review::find_or_fail(review.id).await?;
    assert_eq!(decided.decided_by, Some(case.reviewer.id));

    Ok(())
}

/// What was sent while a group reviewed can still be approved, and without the setting nothing has to be.
#[laravel::test]
async fn without_the_setting_publishing_needs_nobody(app: Application) -> laravel::Result<()> {
    let case = Case::story(app).await?;
    feature::deactivate(settings::reviewers).await?;
    // Also if the page still offered to send it.
    let answer = case.publish_with(&case.project, json!({ "review": true })).await?;
    answer.assert_redirect_to(format!("/presentations/{}", case.made.id));
    assert!(!case.is_waiting().await?);
    let stored = now(&case.made).await?;
    assert!(stored.for_everyone && stored.reviewed_at.is_none() && stored.reviewed_parts.is_none());
    assert!(case.read_by(None).await.is_some());
    let unknown: Uuid = laravel::str::uuid7();
    publish(&case.app, &case.made, &case.author, unknown, 0)
        .await
        .assert_invalid(&["project"]);

    Ok(())
}
