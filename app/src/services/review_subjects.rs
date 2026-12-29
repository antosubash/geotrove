//! What a review can be about, and all of it that an approval counts for. `reviews` holds the rules that are the same for
//! both.

use laravel::db::Condition;
use laravel::lang;
use laravel::str::Uuid;
use serde_json::{Value, json};

use super::details::Settled;
use super::reviews::Wanted;
use super::{hex_sha256, presentations, proposals};
use crate::models::presentation::Content;
use crate::models::{Dataset, DatasetKind, DatasetVersion, Presentation, Project, Review, User};
use crate::policies::Visitor;

pub enum Subject {
    Dataset(Box<Dataset>),
    Presentation(Box<Presentation>),
}

impl From<&Dataset> for Subject {
    fn from(dataset: &Dataset) -> Self {
        Self::Dataset(Box::new(dataset.clone()))
    }
}

impl From<&Presentation> for Subject {
    fn from(presentation: &Presentation) -> Self {
        Self::Presentation(Box::new(presentation.clone()))
    }
}

impl Subject {
    /// Holds what the review is about until the transaction ends, if this visitor decides about it.
    pub async fn held_for(reviewer: &Visitor, review: &Review) -> laravel::Result<Self> {
        if let Some(id) = review.dataset_id {
            let dataset = Dataset::locked_or_404(id, Dataset::reviewed_by(reviewer)).await?;
            return Ok(Self::Dataset(Box::new(dataset)));
        }
        let id = review.presentation_id.ok_or_else(|| laravel::abort(404))?;
        let presentation = Presentation::locked_or_404(id, Presentation::reviewed_by(reviewer)).await?;

        Ok(Self::Presentation(Box::new(presentation)))
    }

    /// Its owner or its author.
    pub fn owner_id(&self) -> u64 {
        match self {
            Self::Dataset(dataset) => dataset.owner_id,
            Self::Presentation(presentation) => presentation.author_id,
        }
    }

    /// The ids of the dataset and of the presentation, of which a review names one.
    pub fn ids(&self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            Self::Dataset(dataset) => (Some(dataset.id), None),
            Self::Presentation(presentation) => (None, Some(presentation.id)),
        }
    }

    /// All reviews of it, also those that are decided.
    pub fn reviews(&self) -> Condition {
        match self {
            Self::Dataset(dataset) => Review::dataset_id.eq(dataset.id),
            Self::Presentation(presentation) => Review::presentation_id.eq(presentation.id),
        }
    }

    /// Whether this person made it or can change it. Then someone else has to look.
    pub async fn is_theirs(&self, person: User) -> laravel::Result<bool> {
        match self {
            Self::Dataset(dataset) => {
                let theirs = Dataset::id.eq(dataset.id) & Dataset::edited_by(&Visitor::in_browser(Some(person)));
                Dataset::query().filter(theirs).exists().await
            }
            Self::Presentation(presentation) => Ok(presentation.author_id == person.id),
        }
    }

    pub fn waits_already(&self) -> String {
        match self {
            Self::Dataset(_) => lang::get!("This dataset waits for a review already. Take that back first."),
            Self::Presentation(_) => lang::get!("This waits for a review already. Take that back first."),
        }
    }

    pub fn has_changed(&self) -> String {
        match self {
            Self::Dataset(_) => {
                lang::get!("The dataset has changed in the meantime. Look at everything again before you decide.")
            }
            Self::Presentation(_) => {
                lang::get!(
                    "What everyone would get has changed in the meantime. Look at everything again before you decide."
                )
            }
        }
    }

    /// Everything that an approval counts for.
    pub async fn state(&self, version_id: Option<Uuid>, wish: &Value) -> laravel::Result<Value> {
        match self {
            Self::Dataset(dataset) => state_of_dataset(dataset, version_id, wish).await,
            Self::Presentation(presentation) => {
                let content = presentations::seen_by_guests(presentation.draft_content()?).await?;
                state_of_presentation(&content, wish)
            }
        }
    }
}

/// What the owner wants, and the details, the level and the versions that everyone would get. Not the photos of a
/// collection, because someone checks each one that comes later, and not how a map looks.
async fn state_of_dataset(dataset: &Dataset, version_id: Option<Uuid>, wish: &Value) -> laravel::Result<Value> {
    // The project that it goes to can be another one.
    let next_project = match wish["project_id"].as_str().and_then(|id| id.parse::<Uuid>().ok()) {
        Some(id) => Project::find(id).await?.map(|project| project.access),
        None => None,
    };
    let versions = if dataset.kind == DatasetKind::Images {
        Vec::new()
    } else {
        let mut opens = DatasetVersion::released_at.is_not_null();
        if let Some(id) = version_id {
            opens |= DatasetVersion::id.eq(id);
        }
        DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(dataset.id) & opens)
            .order_by(DatasetVersion::number.asc())
            .get()
            .await?
    };
    let versions: Vec<_> = versions
        .iter()
        .map(|version| json!([version.id, version.withdrawn_at, version.released_at]))
        .collect();

    Ok(json!({
        "wish": wish,
        "details": Settled::of(dataset),
        "terms": dataset.terms,
        "level": [
            dataset.agreed_access,
            dataset.public_from,
            dataset.on_request,
            dataset.project_id,
            proposals::project_access(dataset).await?,
            next_project,
        ],
        "versions": versions,
    }))
}

/// What the author wants, and the draft as guests get it. The review outlasts the datasets in it, so it keeps no text and
/// no value from them, only a number that stands for all, and the ids of the parts.
pub fn state_of_presentation(content: &Content, wish: &Value) -> laravel::Result<Value> {
    Ok(json!({
        "wish": wish,
        "parts": content.ids(),
        "content": hex_sha256(&serde_json::to_string(content)?),
    }))
}

/// The ids of the parts that whoever approved this state has seen.
pub fn parts_in(state: &Value) -> Value {
    state["parts"].clone()
}

/// What is done if someone approves.
pub async fn asks(review: &Review) -> laravel::Result<Value> {
    match serde_json::from_value(review.wish.clone())? {
        Wanted::Open(agreement) => agreement.shown().await,
        Wanted::Release { version_id } => {
            let version = DatasetVersion::find_or_fail(version_id).await?;
            Ok(json!({ "kind": "release", "number": version.number }))
        }
        Wanted::Publish { project_id, .. } => {
            let project = Project::find(project_id).await?;
            Ok(json!({ "kind": "publish", "project": project.map(|project| project.name) }))
        }
    }
}
