//! Which datasets of a presentation its readers will miss, for its author before it is published.

use std::collections::BTreeMap;

use laravel::str::Uuid;
use serde::Serialize;

use crate::models::presentation::Content;
use crate::models::{DatasetVersion, Project, ProjectAccess};
use crate::policies::{SeenBy, Visitor};

/// One dataset in a content, and how far it is open.
#[derive(Debug, Serialize)]
pub struct Used {
    /// The titles that the author gave the layers and charts from it.
    pub titles: Vec<String>,
    /// Nothing if the author may not open it any more. Then nothing else is said about it either.
    pub dataset: Option<Named>,
    /// Withdrawn or not released yet, so readers do not get it, however far the dataset is open.
    pub is_held_back: bool,
    /// Only for `reaches`: how far a dataset is open is for its owner to know.
    #[serde(skip)]
    seen_by: Option<SeenBy>,
    #[serde(skip)]
    project_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct Named {
    pub id: Uuid,
    pub title: String,
    pub number: i32,
}

/// Every dataset version that a content names, in the order in which it does so first.
pub async fn used_in(author: &Visitor, content: &Content) -> laravel::Result<Vec<Used>> {
    let mut titles: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
    let mut order = Vec::new();
    let of_layers = content
        .layers
        .iter()
        .map(|layer| (layer.version_id, layer.title.as_ref()));
    let of_sections = content
        .sections
        .iter()
        .filter_map(|section| Some((section.chart.as_ref()?.version_id, None)));
    let of_tiles = content
        .tiles
        .iter()
        .filter_map(|tile| Some((tile.chart.as_ref()?.version_id, tile.title.as_ref())));
    for (id, title) in of_layers.chain(of_sections).chain(of_tiles) {
        let titles = titles.entry(id).or_insert_with(|| {
            order.push(id);
            Vec::new()
        });
        if let Some(title) = title.filter(|title| !titles.contains(title)) {
            titles.push(title.clone());
        }
    }

    let usable = DatasetVersion::id.is_in(order.clone()) & DatasetVersion::usable_by(author);
    let versions = DatasetVersion::query()
        .with(DatasetVersion::dataset)
        .filter(usable)
        .get()
        .await?;
    let mut used = Vec::new();
    for id in order {
        let titles = titles.remove(&id).unwrap_or_default();
        used.push(match versions.iter().find(|version| version.id == id) {
            Some(version) => Used {
                titles,
                dataset: Some(Named {
                    id: version.dataset_id,
                    title: version.dataset.title.clone(),
                    number: version.number,
                }),
                is_held_back: version.withdrawn_at.is_some() || version.released_at.is_none(),
                seen_by: Some(version.dataset.seen_by().await?),
                project_id: version.dataset.project_id,
            },
            None => Used {
                titles,
                dataset: None,
                is_held_back: false,
                seen_by: None,
                project_id: None,
            },
        });
    }

    Ok(used)
}

impl Used {
    /// Whether everyone who sees what is published in this project can open the dataset too. It leaves out people whom its
    /// owner shares it with by name.
    pub fn reaches(&self, project: &Project, author_id: u64) -> bool {
        let Some(seen_by) = self.seen_by else {
            return false;
        };
        if self.is_held_back {
            return false;
        }
        // The members that count are those of the dataset's own project.
        let same_project = self.project_id == Some(project.id);

        match (project.access, seen_by) {
            (_, SeenBy::Everyone) => true,
            // Only the author sees it, who can open the dataset.
            (ProjectAccess::Private, _) => project.owner_id == author_id,
            (ProjectAccess::Shared, SeenBy::Members | SeenBy::StaffAndMembers) => same_project,
            (ProjectAccess::Internal, SeenBy::StaffAndMembers) => same_project,
            _ => false,
        }
    }
}
