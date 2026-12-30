//! Which datasets and photos of a presentation its readers will miss, for its author before it is published.

use std::collections::{BTreeMap, BTreeSet};

use laravel::str::Uuid;
use serde::Serialize;

use crate::models::presentation::Content;
use crate::models::{DatasetVersion, Image, Project, ProjectAccess};
use crate::policies::{SeenBy, Visitor};

/// One dataset in a content, or photos of one collection, and how far it is open.
#[derive(Debug, Serialize)]
pub struct Used {
    /// The titles that the author gave the layers and charts from it.
    pub titles: Vec<String>,
    /// Nothing if the author may not open it any more. Then nothing else is said about it either.
    pub dataset: Option<Named>,
    /// Withdrawn or not released yet, so readers do not get it, however far the dataset is open.
    pub is_held_back: bool,
    /// Photos of a collection, and not data of a dataset.
    pub is_photo: bool,
    /// Their licence does not let everyone have them, however far the collection is open.
    pub is_licence_closed: bool,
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
    let of_choice = content.choice.iter().map(|choice| (choice.version_id, None));
    for (id, title) in of_layers.chain(of_sections).chain(of_tiles).chain(of_choice) {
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
                is_photo: false,
                is_licence_closed: false,
                seen_by: Some(version.dataset.seen_by().await?),
                project_id: version.dataset.project_id,
            },
            None => Used {
                titles,
                dataset: None,
                is_held_back: false,
                is_photo: false,
                is_licence_closed: false,
                seen_by: None,
                project_id: None,
            },
        });
    }
    used.extend(photos_in(author, content).await?);

    Ok(used)
}

/// The photos of a content, one entry for all of a collection that reach the same people.
async fn photos_in(author: &Visitor, content: &Content) -> laravel::Result<Vec<Used>> {
    let named = content.images();
    if named.is_empty() {
        return Ok(Vec::new());
    }
    let visible = Image::id.is_in(named) & Image::visible_to(author);
    let images = Image::query()
        .with(Image::dataset)
        .filter(visible.clone())
        .get()
        .await?;
    let presented: Vec<Uuid> = Image::query()
        .filter(visible & Image::presented_to(author))
        .pluck(Image::id)
        .await?;
    let licensed: Vec<Uuid> = Image::query()
        .filter(Image::id.is_in(images.iter().map(|image| image.id)) & Image::has_open_licence())
        .pluck(Image::id)
        .await?;

    let mut used: Vec<Used> = Vec::new();
    let mut groups = BTreeSet::new();
    for id in content.photos().map(|photo| photo.image_id) {
        let image = images.iter().find(|image| image.id == id);
        let seen_by = match image {
            Some(image) => Some(image.dataset.seen_by().await?),
            None => None,
        };
        // Only for what everyone would get is the licence what keeps someone out.
        let group = image.map(|image| {
            let is_licence_closed = seen_by == Some(SeenBy::Everyone) && !licensed.contains(&id);
            (image.dataset_id, !presented.contains(&id), is_licence_closed)
        });
        // One entry also for all that are gone.
        if !groups.insert(group) {
            continue;
        }
        let entry = Used {
            titles: Vec::new(),
            dataset: None,
            is_held_back: false,
            is_photo: true,
            is_licence_closed: false,
            seen_by: None,
            project_id: None,
        };
        let Some((image, (_, is_held_back, is_licence_closed))) = image.zip(group) else {
            used.push(entry);
            continue;
        };
        used.push(Used {
            dataset: Some(Named {
                id: image.dataset_id,
                title: image.dataset.title.clone(),
                number: 0,
            }),
            is_held_back,
            is_licence_closed,
            // Everyone gets only what others may use.
            seen_by: if is_licence_closed {
                Some(SeenBy::Nobody)
            } else {
                seen_by
            },
            project_id: image.dataset.project_id,
            ..entry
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
