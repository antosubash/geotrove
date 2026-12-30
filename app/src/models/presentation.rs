//! Maps, stories and dashboards. They name datasets and never open one: `presentations::shown_to` leaves out what a reader
//! may not open.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use geotrove_tables::SummaryAsked;
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Image, Project, Review, Style, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PresentationKind {
    Map,
    Story,
    Dashboard,
}

#[model]
pub struct Presentation {
    pub id: Uuid,
    pub author_id: u64,
    /// Where it is published. Set exactly while it is.
    pub project_id: Option<Uuid>,
    pub kind: PresentationKind,
    /// A [`Content`] that only its author reads.
    pub draft: Value,
    /// Grows with each change of the draft, so that nobody overwrites a change that they have not seen.
    #[default]
    pub revision: i32,
    /// The token of the last change of the draft, if an assistant made it.
    pub drafted_through: Option<i64>,
    /// The author lets AI assistants read the draft.
    #[default]
    pub open_to_assistants: bool,
    /// The [`Content`] that readers get, each without what they may not open.
    pub published: Option<Value>,
    pub published_at: Option<Timestamp>,
    /// Nobody has to approve it any more before everyone gets it, as far as its project is open.
    #[default]
    pub for_everyone: bool,
    /// When someone approved what is published, if someone has.
    pub reviewed_at: Option<Timestamp>,
    /// The ids of the parts that this person saw. Whoever gets it only because it is for everyone gets no others. Without
    /// a review there is no list, which is not the same as an empty one.
    pub reviewed_parts: Option<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub author: BelongsTo<User>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[has_many]
    pub versions: HasMany<PresentationVersion>,
    #[has_many]
    pub reviews: HasMany<Review>,
    #[has_many]
    pub photos: HasMany<PresentationPhoto>,
}

impl Presentation {
    pub fn draft_content(&self) -> laravel::Result<Content> {
        Ok(Content::deserialize(&self.draft)?)
    }

    pub fn published_content(&self) -> laravel::Result<Option<Content>> {
        Ok(self.published.as_ref().map(Content::deserialize).transpose()?)
    }

    /// The ids of the parts that someone has approved, or nothing if nobody had to.
    pub fn approved_parts(&self) -> laravel::Result<Option<HashSet<String>>> {
        Ok(self.reviewed_parts.as_ref().map(HashSet::deserialize).transpose()?)
    }
}

/// Which versions the contents of a presentation name. For finding the presentations that use a dataset, never for access.
#[model]
pub struct PresentationVersion {
    pub id: u64,
    pub presentation_id: Uuid,
    pub version_id: Uuid,
    pub in_draft: bool,
    pub in_published: bool,
}

/// Which photos the contents of a presentation name, as [`PresentationVersion`] notes its versions.
#[model]
pub struct PresentationPhoto {
    pub id: u64,
    pub presentation_id: Uuid,
    pub image_id: Uuid,
    pub in_draft: bool,
    pub in_published: bool,

    #[belongs_to]
    pub image: BelongsTo<Image>,
}

/// What the file answered to the question of a chart. A version never changes, so the answer does not either.
#[model]
pub struct ChartAnswer {
    pub id: u64,
    pub version_id: Uuid,
    pub question_hash: String,
    /// JSON.
    pub answer: String,
    /// The day on which someone last read it, and roughly when.
    pub used_at: Timestamp,
}

/// What a presentation holds. Fields that are not known are refused.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    pub title: String,
    #[serde(default)]
    pub summary: String,
    /// From bottom to top.
    #[serde(default)]
    pub layers: Vec<MapLayer>,
    /// West, south, east and north of the place that the map shows first.
    #[serde(default)]
    pub view: Option<[f64; 4]>,
    /// Only of a story.
    #[serde(default)]
    pub sections: Vec<Section>,
    /// Only of a dashboard.
    #[serde(default)]
    pub tiles: Vec<Tile>,
    /// Only of a dashboard.
    // Without one it is not written, so that the state which a review was asked for stays the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<Choice>,
}

/// One list of values that a reader chooses from, which narrows the charts and the shapes on the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub values: Vec<String>,
    /// The version that the values were picked from. Only who may open it gets the list.
    pub version_id: Uuid,
    #[serde(default)]
    pub columns: Vec<ChoiceColumn>,
}

/// The column of one table that holds the same values as the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoiceColumn {
    pub version_id: Uuid,
    /// Counted from 1, as in the question of a chart.
    pub layer: usize,
    pub column: String,
}

impl Choice {
    /// The column that narrows the table of this layer, if one does. A question without a layer is about the only one.
    pub fn column_of(&self, version_id: Uuid, layer: Option<usize>) -> Option<&str> {
        let layer = layer.unwrap_or(1);
        let column = self
            .columns
            .iter()
            .find(|column| column.version_id == version_id && column.layer == layer);

        column.map(|column| column.column.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapLayer {
    pub id: String,
    pub version_id: Uuid,
    /// Without one, the title of the dataset.
    #[serde(default)]
    pub title: Option<String>,
    /// Without one, it looks as the owner of the dataset saved it.
    #[serde(default)]
    pub style: Option<Style>,
    #[serde(default = "opaque")]
    pub opacity: f64,
    #[serde(default = "yes")]
    pub shown: bool,
    /// Which map of a raster with several, as [`MapAt`](crate::models::meta::MapAt) counts them.
    #[serde(default)]
    pub variable: usize,
    #[serde(default)]
    pub step: usize,
    /// The layers of a vector file that are switched off.
    #[serde(default)]
    pub off: Vec<String>,
}

impl MapLayer {
    /// As a layer is added: all of the dataset, as the dataset has it.
    pub fn of(id: String, version_id: Uuid) -> Self {
        Self {
            id,
            version_id,
            title: None,
            style: None,
            opacity: opaque(),
            shown: yes(),
            variable: 0,
            step: 0,
            off: Vec::new(),
        }
    }
}

fn opaque() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub view: Option<[f64; 4]>,
    /// The ids of the layers that the map shows here.
    #[serde(default)]
    pub shown: Vec<String>,
    /// The time steps of layers, by their ids.
    #[serde(default)]
    pub steps: BTreeMap<String, usize>,
    #[serde(default)]
    pub chart: Option<Chart>,
    #[serde(default)]
    pub photo: Option<Photo>,
}

/// A photo of a collection that a section shows. Its licence and credit come from the photo itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Photo {
    pub id: String,
    pub image_id: Uuid,
    /// What is in it, for those who cannot see it.
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: TileKind,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub width: Width,
    /// Only of a text.
    #[serde(default)]
    pub text: String,
    /// Of a number, bars or a line, and only of them.
    #[serde(default)]
    pub chart: Option<Chart>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileKind {
    Number,
    Bars,
    Line,
    Text,
    /// The map with the layers of the content.
    Map,
}

impl TileKind {
    pub fn is_chart(self) -> bool {
        matches!(self, Self::Number | Self::Bars | Self::Line)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Width {
    #[default]
    Half,
    Full,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    pub id: String,
    pub version_id: Uuid,
    pub question: SummaryAsked,
}

impl Content {
    pub fn titled(title: String) -> Self {
        Self {
            title,
            ..Self::default()
        }
    }

    pub fn charts(&self) -> impl Iterator<Item = &Chart> {
        let of_sections = self.sections.iter().filter_map(|section| section.chart.as_ref());
        let of_tiles = self.tiles.iter().filter_map(|tile| tile.chart.as_ref());

        of_sections.chain(of_tiles)
    }

    /// Every version that a part of it names.
    pub fn versions(&self) -> BTreeSet<Uuid> {
        let of_layers = self.layers.iter().map(|layer| layer.version_id);

        let of_charts = self.charts().map(|chart| chart.version_id);
        let of_choice = self.choice.iter().map(|choice| choice.version_id);

        // The columns of a choice name no other versions than these.
        of_layers.chain(of_charts).chain(of_choice).collect()
    }

    pub fn photos(&self) -> impl Iterator<Item = &Photo> {
        self.sections.iter().filter_map(|section| section.photo.as_ref())
    }

    /// Every photo that a part of it shows.
    pub fn images(&self) -> BTreeSet<Uuid> {
        self.photos().map(|photo| photo.image_id).collect()
    }

    /// Leaves out each photo that is not kept.
    pub fn keep_photos(&mut self, is_kept: impl Fn(&Uuid) -> bool) {
        for section in &mut self.sections {
            section.photo.take_if(|photo| !is_kept(&photo.image_id));
        }
    }

    /// The ids of all parts.
    pub fn ids(&self) -> Vec<&str> {
        let layers = self.layers.iter().map(|layer| &layer.id);
        let sections = self.sections.iter().map(|section| &section.id);
        let tiles = self.tiles.iter().map(|tile| &tile.id);

        layers
            .chain(sections)
            .chain(tiles)
            .chain(self.charts().map(|chart| &chart.id))
            .chain(self.photos().map(|photo| &photo.id))
            .chain(self.choice.iter().map(|choice| &choice.id))
            .map(String::as_str)
            .collect()
    }

    /// Leaves out each part whose version is not kept, and each mention of it.
    pub fn keep(&mut self, is_kept: impl Fn(&Uuid) -> bool) {
        self.keep_where(|layer| is_kept(&layer.version_id), |chart| is_kept(&chart.version_id));
        self.choice.take_if(|choice| !is_kept(&choice.version_id));
        if let Some(choice) = &mut self.choice {
            choice.columns.retain(|column| is_kept(&column.version_id));
        }
    }

    /// Leaves out each part whose id is not in the list, and each mention of it.
    pub fn keep_parts(&mut self, ids: &HashSet<String>) {
        self.keep_where(|layer| ids.contains(&layer.id), |chart| ids.contains(&chart.id));
        self.sections.retain(|section| ids.contains(&section.id));
        for section in &mut self.sections {
            section.photo.take_if(|photo| !ids.contains(&photo.id));
        }
        self.tiles.retain(|tile| ids.contains(&tile.id));
        self.choice.take_if(|choice| !ids.contains(&choice.id));
    }

    fn keep_where(&mut self, keeps_layer: impl Fn(&MapLayer) -> bool, keeps_chart: impl Fn(&Chart) -> bool) {
        self.layers.retain(keeps_layer);
        let layers: HashSet<&str> = self.layers.iter().map(|layer| layer.id.as_str()).collect();
        for section in &mut self.sections {
            section.shown.retain(|id| layers.contains(id.as_str()));
            section.steps.retain(|id, _| layers.contains(id.as_str()));
            section.chart.take_if(|chart| !keeps_chart(chart));
        }
        self.tiles.retain(|tile| tile.chart.as_ref().is_none_or(&keeps_chart));
    }

    /// Leaves out what holds nothing for a reader. A section without its chart or a map without its layers would say that
    /// something is hidden, so these go whatever the reason is.
    pub fn drop_empty(&mut self) {
        self.sections
            .retain(|section| !section.text.trim().is_empty() || section.chart.is_some() || section.photo.is_some());
        self.tiles
            .retain(|tile| tile.kind != TileKind::Text || tile.title.is_some() || !tile.text.trim().is_empty());
        if self.layers.is_empty() {
            self.tiles.retain(|tile| tile.kind != TileKind::Map);
            // The place that the map opens with is that of what was on it.
            self.view = None;
        }
        // A choice that narrows nothing is not shown, and it names no column of a part that is not there.
        if let Some(mut choice) = self.choice.take() {
            let has_map = self.tiles.iter().any(|tile| tile.kind == TileKind::Map);
            choice.columns.retain(|column| {
                has_map && self.layers.iter().any(|layer| layer.version_id == column.version_id)
                    || self.charts().any(|chart| {
                        chart.version_id == column.version_id && chart.question.layer.unwrap_or(1) == column.layer
                    })
            });
            if !choice.columns.is_empty() {
                self.choice = Some(choice);
            }
        }
    }

    /// Gives each part with an id that is not in `known` a random one, and changes what names it. An id such as “b” would
    /// tell a reader that something before it was left out.
    pub fn rename_new(&mut self, known: &Self) {
        let known: HashSet<&str> = known.ids().into_iter().collect();
        let names: HashMap<String, String> = self
            .ids()
            .into_iter()
            .filter(|id| !known.contains(id))
            .map(|id| (id.to_owned(), laravel::str::random(16)))
            .collect();
        self.rename(&names);
    }

    /// Whether this is what `stored` was made from: the same, but that its new parts have no ids of the server yet.
    pub fn is_repeat_of(&self, stored: &Self) -> bool {
        let names: HashMap<String, String> = self
            .ids()
            .into_iter()
            .zip(stored.ids())
            .map(|(id, name)| (id.to_owned(), name.to_owned()))
            .collect();
        let mut renamed = self.clone();
        renamed.rename(&names);

        serde_json::to_value(renamed).ok() == serde_json::to_value(stored).ok()
    }

    fn rename(&mut self, names: &HashMap<String, String>) {
        let rename = |id: &mut String| {
            if let Some(name) = names.get(id) {
                id.clone_from(name);
            }
        };

        for layer in &mut self.layers {
            rename(&mut layer.id);
        }
        for section in &mut self.sections {
            rename(&mut section.id);
            section.shown.iter_mut().for_each(rename);
            section.steps = std::mem::take(&mut section.steps)
                .into_iter()
                .map(|(mut id, step)| {
                    rename(&mut id);
                    (id, step)
                })
                .collect();
            if let Some(chart) = &mut section.chart {
                rename(&mut chart.id);
            }
            if let Some(photo) = &mut section.photo {
                rename(&mut photo.id);
            }
        }
        for tile in &mut self.tiles {
            rename(&mut tile.id);
            if let Some(chart) = &mut tile.chart {
                rename(&mut chart.id);
            }
        }
        if let Some(choice) = &mut self.choice {
            rename(&mut choice.id);
        }
    }
}
