//! Maps, stories and dashboards, and the right that each person has to one in each situation.
//!
//! `access-presentations.json` lists the rights. Write it by hand from the table in `docs/plans/release-3.md`, never from
//! what the code answers. A new situation also goes into `arrange`. The project contributor of `people` is the author.

use std::collections::{BTreeMap, BTreeSet};

use app::models::presentation::Content;
use app::models::{
    Dataset, DatasetVersion, Presentation, PresentationKind, PresentationVersion, Project, ProjectAccess,
    ProjectMember, User,
};
use laravel::Application;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::testing::{MakesHttpRequests, TestRequest};
use serde::Deserialize;
use serde_json::{Value, json};

use super::People;
use super::levels::project_in;

const LEVELS: &str = include_str!("../access-presentations.json");

/// The person of `people` who makes the presentations.
pub const AUTHOR: &str = "project contributor";

pub const KINDS: [PresentationKind; 3] = [
    PresentationKind::Map,
    PresentationKind::Story,
    PresentationKind::Dashboard,
];

/// Each right holds the ones before it, as far as something is published.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    None,
    See,
    TakeDown,
    Write,
}

/// The right of each person, by situation.
pub fn presentation_levels() -> BTreeMap<String, BTreeMap<String, Reading>> {
    serde_json::from_str(LEVELS).expect("access-presentations.json gives every person a right")
}

/// The entry of `presentation_levels` for what is published in the project that a situation of the dataset comes with.
pub fn published_in(situation: &str) -> &'static str {
    match project_in(situation) {
        "private project" => "published in a private project",
        "internal project" => "published in an internal project",
        "public project" => "published in a public project",
        _ => "published in a shared project",
    }
}

/// A content of this kind with a part from this version in each place that can hold one. Each names `secret`.
pub fn content_with(kind: PresentationKind, version_id: Uuid, secret: &str) -> Value {
    let style = json!({ "type": "vector", "layers": [{
        "layer": "places", "colour": "#112233", "mode": "categories", "by": "country",
        "stops": [{ "value": secret, "colour": "#445566", "label": secret }], "label": null, "popup": [secret],
    }] });
    let layer = json!({
        "id": format!("layer-{secret}"), "version_id": version_id, "title": secret, "style": style, "off": [secret],
    });
    let chart = |place: &str| {
        json!({ "id": format!("{place}-{secret}"), "version_id": version_id, "question": {
            "layer": 1, "filters": [{ "column": "country", "is": "not_equal", "value": secret }], "group_by": ["country"],
        } })
    };
    let mut content = json!({ "title": "Rain and harvests", "summary": "Two dry years.", "layers": [layer] });
    match kind {
        PresentationKind::Map => {}
        PresentationKind::Story => {
            let mut steps = serde_json::Map::new();
            steps.insert(format!("layer-{secret}"), json!(0));
            content["sections"] = json!([
                { "id": "words", "text": "It began in spring.", "shown": [format!("layer-{secret}")], "steps": steps },
                { "id": "picture", "chart": chart("section") },
            ]);
        }
        PresentationKind::Dashboard => {
            content["tiles"] = json!([
                { "id": "note", "type": "text", "text": "All in tonnes." },
                { "id": format!("tile-{secret}"), "type": "bars", "title": secret, "chart": chart("tile") },
                { "id": format!("map-{secret}"), "type": "map" },
            ]);
            content["choice"] = json!({
                "id": format!("choice-{secret}"), "title": secret, "values": [secret], "version_id": version_id,
                "columns": [{ "version_id": version_id, "layer": 1, "column": "country" }],
            });
        }
    }

    content
}

/// A draft with this content, as if it had been saved. The checks of the content are skipped.
pub async fn draft_by(author: &User, kind: PresentationKind, content: &Value) -> laravel::Result<Presentation> {
    let presentation = create!(Presentation {
        author_id: author.id,
        kind: kind,
        draft: content.clone(),
    })
    .await?;
    let read: Content = serde_json::from_value(content.clone())?;
    let versions: BTreeSet<Uuid> = read.versions();
    for version_id in versions {
        create!(PresentationVersion {
            presentation_id: presentation.id,
            version_id: version_id,
            in_draft: true,
            in_published: false,
        })
        .await?;
    }

    Ok(presentation)
}

/// Publishes the draft without the page, whatever its author may do.
pub async fn publish_in(presentation: &mut Presentation, project: &Project) -> laravel::Result<()> {
    update!(presentation {
        project_id: project.id,
        published: presentation.draft.clone(),
        published_at: laravel::now(),
        for_everyone: true,
    })
    .await?;
    let noted = PresentationVersion::presentation_id.eq(presentation.id);
    update!(PresentationVersion::query().filter(noted) { in_published: true }).await?;

    Ok(())
}

/// A presentation by the author of `people` in a situation from `access-presentations.json`. What is published is called
/// “Rain and harvests”, and a draft that differs from it “Unpublished”.
pub async fn arrange(situation: &str, people: &People, kind: PresentationKind) -> laravel::Result<Presentation> {
    let author = people.named(AUTHOR);
    let content = json!({ "title": "Rain and harvests" });
    let mut made = draft_by(author, kind, &content).await?;
    let access = match situation {
        "draft without a project" | "taken down" => None,
        "published in a private project" | "published in a project that has become private" => {
            Some(ProjectAccess::Private)
        }
        "draft of something published"
        | "published in a shared project"
        | "published by someone who has left the project" => Some(ProjectAccess::Shared),
        "published in an internal project" => Some(ProjectAccess::Internal),
        "published in a public project" | "published in a public project, not for everyone" => {
            Some(ProjectAccess::Public)
        }
        other => panic!("say in `arrange` in app/tests/support/presentations.rs what this is: {other}"),
    };
    // As it is now, because Laravel only stores what differs from what was loaded.
    let mut project = Project::find_or_fail(people.project.id).await?;
    if situation == "published in a project that has become private" {
        update!(project {
            access: ProjectAccess::Public
        })
        .await?;
    }
    if situation == "taken down" {
        update!(project {
            access: ProjectAccess::Public
        })
        .await?;
        publish_in(&mut made, &project).await?;
        app::services::publishing::take_down(&app::policies::Visitor::in_browser(Some(author.clone())), made.id)
            .await?;
    }
    if let Some(access) = access {
        publish_in(&mut made, &project).await?;
        update!(project { access: access }).await?;
    }
    if situation == "published in a public project, not for everyone" {
        update!(made { for_everyone: false }).await?;
    }
    if situation == "published by someone who has left the project" {
        ProjectMember::query()
            .filter(ProjectMember::project_id.eq(project.id) & ProjectMember::user_id.eq(author.id))
            .delete()
            .await?;
    }
    let mut made = Presentation::find_or_fail(made.id).await?;
    update!(made {
        draft: json!({ "title": "Unpublished" })
    })
    .await?;

    Ok(made)
}

/// Makes it a vector file with one layer that has a table. One column ends in a space.
pub async fn vector_facts(version: &mut DatasetVersion) -> laravel::Result<()> {
    let field = |name: &str, kind: &str| json!({ "name": name, "type": kind });
    let facts = json!({
        "layers": [{
            "name": "places", "geometry": "point",
            "fields": [field("country", "string"), field("people ", "number")],
            "source": { "crs": "EPSG:4326", "rows": 48, "columns": [] },
        }],
        "tables": 1, "minzoom": 0, "maxzoom": 8, "bounds": [-25.0, 34.0, 45.0, 72.0],
    });

    update!(version {
        kind: app::models::Kind::Vector,
        meta: facts
    })
    .await
}

/// A ready vector file of this dataset, without any stored file.
pub async fn vector_of(dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    let mut version = super::version_of(dataset).await?;
    vector_facts(&mut version).await?;

    Ok(version)
}

pub fn save(app: &Application, made: &Presentation, author: &User, revision: i32, content: &Value) -> TestRequest {
    app.put(format!("/presentations/{}/draft", made.id))
        .header("accept", "application/json")
        .json(json!({ "revision": revision, "content": content }))
        .acting_as(author)
}

pub fn publish(app: &Application, made: &Presentation, author: &User, project: Uuid, revision: i32) -> TestRequest {
    app.post(format!("/presentations/{}/publish", made.id))
        .json(json!({ "project": project, "revision": revision, "confirmed": true }))
        .acting_as(author)
}

/// Someone with a dataset of their own, a vector file in it, and an empty draft.
pub struct Case {
    pub author: User,
    pub dataset: Dataset,
    pub version: DatasetVersion,
    pub made: Presentation,
}

pub async fn case(kind: PresentationKind) -> laravel::Result<Case> {
    let author = super::user().await?;
    let dataset = super::dataset_of(&author).await?;
    let version = vector_of(&dataset).await?;
    let made = draft_by(&author, kind, &json!({ "title": "Rain" })).await?;

    Ok(Case {
        author,
        dataset,
        version,
        made,
    })
}

pub async fn now(made: &Presentation) -> laravel::Result<Presentation> {
    Presentation::find_or_fail(made.id).await
}

/// Which versions the database says that it names, and whether in the draft and in what is published.
pub async fn noted(made: &Presentation) -> laravel::Result<Vec<(Uuid, bool, bool)>> {
    let rows = PresentationVersion::query()
        .filter(PresentationVersion::presentation_id.eq(made.id))
        .order_by(PresentationVersion::version_id.asc())
        .get()
        .await?;

    Ok(rows
        .iter()
        .map(|row| (row.version_id, row.in_draft, row.in_published))
        .collect())
}
