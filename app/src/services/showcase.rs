//! Where maps, stories and dashboards are listed: the page of a project, the start page and the page of a dataset.
//! Every list of what is published starts from `Presentation::visible_to`, and shows what `shown_to` gives.

use std::collections::BTreeSet;

use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::presentation::Content;
use crate::models::{Dataset, DatasetVersion, Presentation, PresentationKind, PresentationVersion, Project, Review};
use crate::policies::Visitor;
use crate::services::presentations;

/// The most that the page of a dataset names.
const ON_A_DATASET: u64 = 20;
/// The most that the owner of a project chooses from, the newest first.
const TO_CHOOSE: u64 = 50;

/// The address of a small picture of what is on its map. `content` is what the visitor gets, or a draft for whoever
/// writes it, because the address names a version.
pub fn picture_of(presentation: &Presentation, content: &Content) -> Option<String> {
    let layers = || content.layers.iter().rev();
    let top = match presentation.kind {
        // Each section says which layers it shows.
        PresentationKind::Story => content
            .sections
            .iter()
            .find_map(|section| layers().find(|layer| section.shown.contains(&layer.id))),
        _ => layers().find(|layer| layer.shown),
    };

    top.map(|layer| format!("/versions/{}/picture", layer.version_id))
}

/// `content` is the same as for `picture_of`.
fn entry(presentation: &Presentation, content: &Content) -> Value {
    json!({
        "id": presentation.id,
        "kind": presentation.kind,
        "title": content.title,
        "summary": content.summary,
        "picture": picture_of(presentation, content),
    })
}

/// The entries of a list, made from what the visitor gets of each.
pub async fn cards(visitor: &Visitor, found: &[Presentation]) -> laravel::Result<Vec<Value>> {
    let mut cards = Vec::new();
    for presentation in found {
        if let Some(content) = presentations::shown_to(visitor, presentation).await? {
            cards.push(entry(presentation, &content));
        }
    }

    Ok(cards)
}

/// The newest of those that the visitor may read.
pub async fn newest(visitor: &Visitor, limit: u64) -> laravel::Result<Vec<Value>> {
    let found = Presentation::query()
        .filter(Presentation::visible_to(visitor))
        .order_by(Presentation::published_at.desc())
        .order_by(Presentation::id.desc())
        .limit(limit)
        .get()
        .await?;

    cards(visitor, &found).await
}

/// Those of this visitor that wait for someone to approve them for this project. The draft is what was sent, because a
/// change ends the review.
pub async fn waiting(visitor: &Visitor, project_id: Uuid) -> laravel::Result<Vec<Value>> {
    let theirs = Review::waiting() & Review::presentation.exists_where(Presentation::written_by(visitor));
    let reviews = Review::query()
        .with(Review::presentation)
        .filter(theirs)
        .order_by(Review::created_at.desc())
        .order_by(Review::id.desc())
        .get()
        .await?;
    let there = project_id.to_string();
    let mut waiting = Vec::new();
    for review in reviews {
        if review.wish["project_id"].as_str() != Some(there.as_str()) {
            continue;
        }
        if let Some(presentation) = review.presentation.as_ref() {
            waiting.push(entry(presentation, &presentation.draft_content()?));
        }
    }

    Ok(waiting)
}

/// What the owner of a project can put first: all that is published in it.
pub async fn choices(visitor: &Visitor, project_id: Uuid) -> laravel::Result<Vec<Value>> {
    let there = Presentation::project_id.eq(project_id) & Presentation::visible_to(visitor);
    let found = Presentation::query()
        .filter(there)
        .order_by(Presentation::published_at.desc())
        .order_by(Presentation::id.desc())
        .limit(TO_CHOOSE)
        .get()
        .await?;

    cards(visitor, &found).await
}

/// Those in which this visitor finds the dataset.
pub async fn showing(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Vec<Value>> {
    let theirs: Vec<Uuid> = DatasetVersion::query()
        .filter(DatasetVersion::dataset_id.eq(dataset.id) & DatasetVersion::presented_to(visitor))
        .pluck(DatasetVersion::id)
        .await?;
    if theirs.is_empty() {
        return Ok(Vec::new());
    }
    let named = PresentationVersion::in_published.eq(true) & PresentationVersion::version_id.is_in(theirs.clone());
    let candidates = Presentation::query()
        .filter(Presentation::visible_to(visitor) & Presentation::versions.exists_where(named))
        .order_by(Presentation::published_at.desc())
        .order_by(Presentation::id.desc())
        .limit(ON_A_DATASET)
        .get()
        .await?;

    let theirs: BTreeSet<Uuid> = theirs.into_iter().collect();
    let mut shown = Vec::new();
    for presentation in &candidates {
        // A reader may get less than what is published, and must not learn that the data is in the rest.
        let Some(content) = presentations::shown_to(visitor, presentation).await? else {
            continue;
        };
        if !content.versions().is_disjoint(&theirs) {
            shown.push(entry(presentation, &content));
        }
    }

    Ok(shown)
}

/// Writes what a project says about itself and which presentation leads. What is not given stays.
pub async fn present(
    visitor: &Visitor,
    project: &Project,
    about: Option<Option<String>>,
    leading: Option<Option<Uuid>>,
) -> laravel::Result<()> {
    if let Some(Some(id)) = leading {
        let there = Presentation::id.eq(id) & Presentation::project_id.eq(project.id);
        let found = Presentation::query().filter(there & Presentation::visible_to(visitor));
        if !found.exists().await? {
            invalid!(leading => lang::get!("Choose one that is published in this project."));
        }
    }
    // As it is now, because Laravel only stores what differs from what was loaded.
    let mut project = Project::find_or_fail(project.id).await?;
    if let Some(about) = about {
        update!(project { about: about }).await?;
    }
    if let Some(leading) = leading {
        update!(project {
            leading_presentation_id: leading
        })
        .await?;
    }

    Ok(())
}
