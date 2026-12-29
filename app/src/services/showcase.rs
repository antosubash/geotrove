//! Where maps, stories and dashboards are listed: the page of a project, the start page and the page of a dataset.
//! Every list starts from `Presentation::visible_to`.

use std::collections::BTreeSet;

use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{Dataset, DatasetVersion, Presentation, PresentationVersion, Project};
use crate::policies::Visitor;
use crate::services::presentations;

/// The most that the page of a dataset names.
const ON_A_DATASET: u64 = 20;
/// The most that the owner of a project chooses from, the newest first.
const TO_CHOOSE: u64 = 100;

/// One entry of a list. Title and summary are what `presentations::shown_to` never leaves out.
pub fn card(presentation: &Presentation) -> Value {
    let text = |name: &str| {
        let value = presentation
            .published
            .as_ref()
            .and_then(|published| published.get(name));
        value.and_then(Value::as_str).unwrap_or_default()
    };

    json!({
        "id": presentation.id,
        "kind": presentation.kind,
        "title": text("title"),
        "summary": text("summary"),
    })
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

    Ok(found.iter().map(card).collect())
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

    Ok(found.iter().map(card).collect())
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
        let Some(content) = presentation.published_content()? else {
            continue;
        };
        // A reader may get less than what is published, and must not learn that the data is in the rest.
        let content = presentations::shown_to(visitor, content).await?;
        if !content.versions().is_disjoint(&theirs) {
            shown.push(card(presentation));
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
