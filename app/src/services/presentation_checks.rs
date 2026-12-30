//! What a map, a story or a dashboard may hold, checked before it is stored. Each fault names its place.

use std::collections::{BTreeMap, HashSet};

use geotrove_tables::{MOST_ACROSS, MOST_FILTERS, SummaryAsked};
use laravel::container::Inject;
use laravel::lang;
use laravel::str::Uuid;
use laravel::validation::{InvalidInput, ValidationError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::error::Category;

use crate::models::meta::FieldType;
use crate::models::meta::MapAt;
use crate::models::presentation::{Chart, Choice, ChoiceColumn, Content, MapLayer, TileKind};
use crate::models::{DatasetVersion, Image, Meta, PresentationKind, Style};
use crate::policies::Visitor;
use crate::services::large_files::LargeFiles;
use crate::services::styles;
use crate::services::tiles::{MapFile, Tiles};

const MOST_LAYERS: usize = 10;
const MOST_SECTIONS: usize = 50;
const MOST_TILES: usize = 12;
const MOST_VALUES: usize = 20;
/// In characters.
const LONGEST_TITLE: usize = 255;
const LONGEST_TEXT: usize = 10_000;
const LONGEST_ID: usize = 100;
const MOST_BYTES: usize = 1_000_000;

/// A changed draft, as it is sent.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub revision: i32,
    pub content: Content,
}

/// A new draft that a program sends whole.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct New {
    pub kind: PresentationKind,
    pub content: Content,
}

/// Collects what is wrong, by the place in the content.
#[derive(Default)]
struct Faults(InvalidInput);

impl Faults {
    fn add(&mut self, place: impl AsRef<str>, problem: impl Into<String>) {
        self.0.add(format!("content.{}", place.as_ref()), problem);
    }

    fn found(self) -> laravel::Result<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ValidationError::Invalid(self.0).into())
        }
    }
}

/// Reads a changed draft from the body as it came. Laravel would trim its texts, but the names of columns and values
/// match only with their spaces.
pub fn read(body: &[u8]) -> laravel::Result<Change> {
    let mut change: Change = parse(body)?;
    with_points(&mut change.content);

    Ok(change)
}

/// The same for a new draft.
pub fn read_new(body: &[u8]) -> laravel::Result<New> {
    let mut new: New = parse(body)?;
    with_points(&mut new.content);

    Ok(new)
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> laravel::Result<T> {
    let mut json = serde_json::Deserializer::from_slice(body);
    let read: T = serde_path_to_error::deserialize(&mut json).map_err(|error| {
        let place = error.path().to_string().replace('[', ".").replace(']', "");
        match error.inner().classify() {
            Category::Data => {
                let mut faults = InvalidInput::new();
                // The reason is in English and for whoever writes programs: no page sends such a content.
                faults.add(place, error.inner().to_string());
                ValidationError::Invalid(faults).into()
            }
            _ => laravel::abort_with(400, lang::get!("Send the draft as JSON.")),
        }
    })?;
    json.end()
        .map_err(|_| laravel::abort_with(400, lang::get!("Send the draft as JSON.")))?;

    Ok(read)
}

/// A stored stop of a number column has a point, and a page sends a whole number without one. They must read the same,
/// or an unchanged layer would be checked again, and a save sent again would look like another one.
fn with_points(content: &mut Content) {
    for layer in &mut content.layers {
        let Some(Style::Vector { layers }) = &mut layer.style else {
            continue;
        };
        for stop in layers.iter_mut().flat_map(|layer| &mut layer.stops) {
            if let Some(number) = stop.value.as_f64() {
                stop.value = Value::from(number);
            }
        }
    }
}

/// Checks all that needs no dataset: sizes, ids and what refers to them, and what the kind can hold.
pub fn shape(content: &Content, kind: PresentationKind) -> laravel::Result<()> {
    let mut faults = Faults::default();
    let stored = serde_json::to_value(content)?;
    if stored.to_string().len() > MOST_BYTES {
        faults.add(
            "title",
            lang::get!("This is too much. All texts, layers and charts together may have 1 MB."),
        );
        return faults.found();
    }
    if holds_nul(&stored) {
        faults.add(
            "title",
            lang::get!("A text contains a character that cannot be stored."),
        );
    }

    if content.title.trim().is_empty() {
        faults.add("title", lang::get!("Enter a title."));
    }
    title(&mut faults, "title", Some(&content.title));
    text(&mut faults, "summary", &content.summary);
    view(&mut faults, "view", content.view);
    for (place, length, most) in [
        ("layers", content.layers.len(), MOST_LAYERS),
        ("sections", content.sections.len(), MOST_SECTIONS),
        ("tiles", content.tiles.len(), MOST_TILES),
    ] {
        if length > most {
            faults.add(place, lang::get!("There can be at most :most.", most = most));
        }
    }
    if kind != PresentationKind::Story && !content.sections.is_empty() {
        faults.add("sections", lang::get!("Only a story has sections."));
    }
    if kind != PresentationKind::Dashboard && !content.tiles.is_empty() {
        faults.add("tiles", lang::get!("Only a dashboard has tiles."));
    }

    let mut ids = HashSet::new();
    if !content
        .ids()
        .into_iter()
        .all(|id| !id.is_empty() && id.chars().count() <= LONGEST_ID && ids.insert(id))
    {
        faults.add("title", lang::get!("Each part needs an id of its own."));
    }

    for (index, layer) in content.layers.iter().enumerate() {
        title(&mut faults, &format!("layers.{index}.title"), layer.title.as_deref());
        if !(0.0..=1.0).contains(&layer.opacity) {
            faults.add(
                format!("layers.{index}.opacity"),
                lang::get!("The opacity has to be between 0 and 1."),
            );
        }
    }
    let layers: HashSet<&str> = content.layers.iter().map(|layer| layer.id.as_str()).collect();
    for (index, section) in content.sections.iter().enumerate() {
        text(&mut faults, &format!("sections.{index}.text"), &section.text);
        if let Some(photo) = &section.photo
            && photo.description.chars().count() > LONGEST_TITLE
        {
            faults.add(
                format!("sections.{index}.photo.description"),
                lang::get!("A description may have at most :most characters.", most = LONGEST_TITLE),
            );
        }
        view(&mut faults, &format!("sections.{index}.view"), section.view);
        if let Some(chart) = &section.chart
            && !can_be_drawn(None, &chart.question)
        {
            faults.add(format!("sections.{index}.chart.question"), no_chart());
        }
        let unique: HashSet<_> = section.shown.iter().collect();
        if unique.len() < section.shown.len()
            || !section
                .shown
                .iter()
                .chain(section.steps.keys())
                .all(|id| layers.contains(id.as_str()))
        {
            faults.add(
                format!("sections.{index}.shown"),
                lang::get!("This section names a layer that is not there."),
            );
        }
    }
    for (index, tile) in content.tiles.iter().enumerate() {
        title(&mut faults, &format!("tiles.{index}.title"), tile.title.as_deref());
        text(&mut faults, &format!("tiles.{index}.text"), &tile.text);
        if tile.kind.is_chart() != tile.chart.is_some() || tile.kind != TileKind::Text && !tile.text.is_empty() {
            faults.add(
                format!("tiles.{index}"),
                lang::get!("This tile does not hold what its type needs."),
            );
        }
    }
    for (index, tile) in content.tiles.iter().enumerate() {
        if let Some(chart) = &tile.chart
            && !can_be_drawn(Some(tile.kind), &chart.question)
        {
            faults.add(format!("tiles.{index}.chart.question"), no_chart());
        }
    }
    if content.tiles.iter().filter(|tile| tile.kind == TileKind::Map).count() > 1 {
        faults.add("tiles", lang::get!("A dashboard has one map at most."));
    }
    if let Some(choice) = &content.choice {
        of_choice(&mut faults, content, kind, choice);
    }

    faults.found()
}

fn of_choice(faults: &mut Faults, content: &Content, kind: PresentationKind, choice: &Choice) {
    if kind != PresentationKind::Dashboard {
        faults.add("choice", lang::get!("Only a dashboard has a choice."));
    }
    title(faults, "choice.title", Some(&choice.title));
    let unique: HashSet<_> = choice.values.iter().collect();
    if !(1..=MOST_VALUES).contains(&choice.values.len()) || unique.len() < choice.values.len() {
        faults.add(
            "choice.values",
            lang::get!("Pick from 1 to :most different values.", most = MOST_VALUES),
        );
    }
    for value in &choice.values {
        title(faults, "choice.values", Some(value));
    }
    let mut tables = HashSet::new();
    for (index, column) in choice.columns.iter().enumerate() {
        let is_used = content.layers.iter().any(|layer| layer.version_id == column.version_id)
            || content.charts().any(|chart| chart.version_id == column.version_id);
        if !is_used || column.layer == 0 || !tables.insert((column.version_id, column.layer)) {
            faults.add(
                format!("choice.columns.{index}"),
                lang::get!("Choose one column for each table of a dataset on this dashboard."),
            );
        }
    }
    for (index, tile) in content.tiles.iter().enumerate() {
        if let Some(chart) = &tile.chart
            && chart.question.filters.len() >= MOST_FILTERS
            && choice.column_of(chart.version_id, chart.question.layer).is_some()
        {
            faults.add(
                format!("tiles.{index}.chart.question"),
                lang::get!("This chart has too many filters for a choice to add one."),
            );
        }
    }
}

/// Whether the question gives one number, or one for each bar or point. A chart in a story has no kind: it is a number
/// without groups, a line if they come in their own order, and bars otherwise.
fn can_be_drawn(kind: Option<TileKind>, question: &SummaryAsked) -> bool {
    let groups = question.group_by.len();
    if let Some(across) = &question.across {
        // A line with a point for each column. A story stores no kind, and draws it as one.
        return matches!(kind, Some(TileKind::Line) | None)
            && groups == 0
            && question.summaries.is_empty()
            && !question.in_order
            && !question.lowest_first
            && question.limit.is_none()
            && (1..=MOST_ACROSS).contains(&across.columns.len());
    }
    let fits = match kind {
        Some(TileKind::Number) => groups == 0,
        Some(TileKind::Line) => groups == 1 && question.in_order,
        Some(_) => groups == 1,
        None => groups <= 1,
    };

    fits && question.summaries.len() <= 1
}

fn no_chart() -> String {
    lang::get!(
        "A chart shows one result: as a number without groups, or as bars or a line for the groups of one column. Those of a line come in their own order. A line can instead run across several columns, with `across`."
    )
}

/// PostgreSQL cannot store this character in JSON.
fn holds_nul(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains('\0'),
        Value::Array(values) => values.iter().any(holds_nul),
        Value::Object(fields) => fields
            .iter()
            .any(|(name, value)| name.contains('\0') || holds_nul(value)),
        _ => false,
    }
}

fn title(faults: &mut Faults, place: &str, title: Option<&str>) {
    if title.is_some_and(|title| title.chars().count() > LONGEST_TITLE) {
        faults.add(
            place,
            lang::get!("A title may have at most :most characters.", most = LONGEST_TITLE),
        );
    }
}

fn text(faults: &mut Faults, place: &str, text: &str) {
    if text.chars().count() > LONGEST_TEXT {
        faults.add(
            place,
            lang::get!("A text may have at most :most characters.", most = LONGEST_TEXT),
        );
    }
}

fn view(faults: &mut Faults, place: &str, view: Option<[f64; 4]>) {
    let is_place = |[west, south, east, north]: [f64; 4]| {
        // A map that crosses longitude 180 goes on counting.
        -360.0 <= west && west <= east && east <= 360.0 && -90.0 <= south && south <= north && north <= 90.0
    };
    if !view.is_none_or(is_place) {
        faults.add(place, lang::get!("This is no place on the map."));
    }
}

/// Checks each part that names a dataset against its file. A part that is stored like this already is not checked again,
/// so that its author can go on saving after losing access to a dataset. Any other part needs that access now, and is
/// refused in the same words whether the version is hidden or does not exist. A new style is put in order on the way, as the
/// style page does it.
pub async fn parts(
    visitor: &Visitor,
    content: &mut Content,
    stored: &Content,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<()> {
    let mut faults = Faults::default();
    let layers: Vec<_> = content
        .layers
        .iter()
        .enumerate()
        .filter(|(_, layer)| {
            let before = stored.layers.iter().find(|before| before.id == layer.id);
            !before.is_some_and(|before| reads_the_same(before, layer))
        })
        .collect();
    let of_sections = content.sections.iter().enumerate().filter_map(|(index, section)| {
        let chart = section.chart.as_ref()?;
        Some((format!("sections.{index}.chart"), chart))
    });
    let of_tiles = content.tiles.iter().enumerate().filter_map(|(index, tile)| {
        let chart = tile.chart.as_ref()?;
        Some((format!("tiles.{index}.chart"), chart))
    });
    let mut charts = Vec::new();
    for (place, chart) in of_sections.chain(of_tiles) {
        if !is_stored(chart, stored)? {
            charts.push((place, chart));
        }
    }

    // A column that is stored like this already was checked, as was the version of an unchanged list.
    let before = stored.choice.as_ref();
    let source = content
        .choice
        .as_ref()
        .map(|choice| choice.version_id)
        .filter(|version| before.is_none_or(|before| before.version_id != *version));
    let columns: Vec<(usize, &ChoiceColumn)> = content
        .choice
        .iter()
        .flat_map(|choice| choice.columns.iter().enumerate())
        .filter(|(_, column)| before.is_none_or(|before| !before.columns.contains(column)))
        .collect();

    let with_steps = content.layers.iter().filter(|layer| {
        let mut sections = content.sections.iter();
        sections.any(|section| section.steps.contains_key(&layer.id))
    });
    let named: HashSet<Uuid> = layers
        .iter()
        .map(|(_, layer)| *layer)
        .chain(with_steps)
        .map(|layer| layer.version_id)
        .chain(charts.iter().map(|(_, chart)| chart.version_id))
        .chain(source)
        .chain(columns.iter().map(|(_, column)| column.version_id))
        .collect();
    let mut open = BTreeMap::new();
    if !named.is_empty() {
        let usable = DatasetVersion::id.is_in(named) & DatasetVersion::usable_by(visitor);
        for version in DatasetVersion::query().filter(usable).get().await? {
            open.insert(version.id, (Meta::of(&version)?, version));
        }
    }

    let mut styles = Vec::new();
    for (index, layer) in layers {
        match open.get(&layer.version_id) {
            Some((meta, version)) => match on_file(layer, version, meta, tiles, files).await? {
                Ok(style) => styles.push((index, style)),
                Err((field, problem)) => faults.add(format!("layers.{index}.{field}"), problem),
            },
            None => faults.add(format!("layers.{index}.version_id"), not_open()),
        }
    }
    for (place, chart) in charts {
        match open.get(&chart.version_id) {
            Some((Meta::Raster(_), _)) => faults.add(format!("{place}.version_id"), only_vector()),
            Some((meta, _)) => {
                let tables = meta.tables().len();
                let layer = chart.question.layer;
                let exists = layer.map_or(tables == 1, |layer| (1..=tables).contains(&layer));
                if !exists {
                    faults.add(
                        format!("{place}.question"),
                        lang::get!("Choose a layer of the file that has a table."),
                    );
                }
            }
            None => faults.add(format!("{place}.version_id"), not_open()),
        }
    }

    if let Some(source) = source {
        match open.get(&source) {
            Some((Meta::Vector(_) | Meta::Table(_), _)) => {}
            Some((Meta::Raster(_), _)) => faults.add("choice.version_id", only_vector()),
            None => faults.add("choice.version_id", not_open()),
        }
    }
    for (index, column) in columns {
        let place = format!("choice.columns.{index}");
        match open.get(&column.version_id) {
            Some((Meta::Raster(_), _)) => faults.add(place, only_vector()),
            Some((meta, _)) if holds_texts(meta, column) => {}
            Some(_) => faults.add(place, lang::get!("Choose a column with text.")),
            None => faults.add(place, not_open()),
        }
    }

    // As with charts: a photo that is stored like this is not asked about again.
    let before: Vec<_> = stored.photos().map(|photo| (&photo.id, photo.image_id)).collect();
    let photos: Vec<_> = content
        .sections
        .iter()
        .enumerate()
        .filter_map(|(index, section)| Some((index, section.photo.as_ref()?)))
        .filter(|(_, photo)| !before.contains(&(&photo.id, photo.image_id)))
        .collect();
    if !photos.is_empty() {
        let named = Image::id.is_in(photos.iter().map(|(_, photo)| photo.image_id));
        let presented: Vec<Uuid> = Image::query()
            .filter(named & Image::presented_to(visitor))
            .pluck(Image::id)
            .await?;
        for (index, photo) in photos {
            if !presented.contains(&photo.image_id) {
                faults.add(
                    format!("sections.{index}.photo.image_id"),
                    lang::get!("There is no photo with this id that you can open."),
                );
            }
        }
    }

    // The steps of sections go with their layers. One of a dataset that is closed now is left as it is.
    for (index, section) in content.sections.iter().enumerate() {
        for (id, step) in &section.steps {
            let layer = content.layers.iter().find(|layer| layer.id == *id);
            if let Some((layer, (meta, _))) = layer.and_then(|layer| Some((layer, open.get(&layer.version_id)?)))
                && !has_map(meta, layer.variable, *step)
            {
                faults.add(format!("sections.{index}.steps"), no_map());
            }
        }
    }
    for (index, style) in styles {
        content.layers[index].style = style;
    }

    faults.found()
}

/// Whether the column is text in the table, which the charts ask, and for a vector file also in the tiles, which the map
/// draws.
fn holds_texts(meta: &Meta, column: &ChoiceColumn) -> bool {
    let Some(index) = column.layer.checked_sub(1) else {
        return false;
    };
    let in_table = meta.tables().get(index).is_some_and(|(_, columns)| {
        let mut columns = columns.iter();
        columns.any(|one| one.name == column.column && one.kind == "String")
    });
    let in_tiles = || match meta {
        Meta::Vector(vector) => vector.layers.get(index).is_some_and(|layer| {
            let mut fields = layer.fields.iter();
            fields.any(|one| one.name == column.column && one.kind == FieldType::String)
        }),
        _ => true,
    };

    in_table && in_tiles()
}

fn only_vector() -> String {
    lang::get!("Only vector data and tables have rows to ask about.")
}

/// Said of a table as a layer of a map.
fn no_places() -> String {
    lang::get!("This file has no places, so it cannot be used here.")
}

fn not_open() -> String {
    lang::get!("There is no dataset version with this id that you can open.")
}

fn no_map() -> String {
    lang::get!("The file has no map for this variable and time.")
}

/// Whether all that is taken from the file stays as it was.
fn reads_the_same(before: &MapLayer, layer: &MapLayer) -> bool {
    before.version_id == layer.version_id
        && before.style == layer.style
        && before.variable == layer.variable
        && before.step == layer.step
        && before.off == layer.off
}

fn is_stored(chart: &Chart, stored: &Content) -> laravel::Result<bool> {
    fn text(chart: &Chart) -> laravel::Result<String> {
        #[derive(Serialize)]
        struct Asked<'a>(Uuid, &'a geotrove_tables::SummaryAsked);

        Ok(serde_json::to_string(&Asked(chart.version_id, &chart.question))?)
    }

    match stored.charts().find(|before| before.id == chart.id) {
        Some(before) => Ok(text(before)? == text(chart)?),
        None => Ok(false),
    }
}

fn has_map(meta: &Meta, variable: usize, step: usize) -> bool {
    let at = MapAt { variable, step };
    match meta {
        Meta::Raster(raster) => raster.map_name(at).is_some(),
        Meta::Vector(_) => at == MapAt::default(),
        Meta::Table(_) => false,
    }
}

/// Gives the style as it is stored, or says which field of the layer does not fit the file, and why.
async fn on_file(
    layer: &MapLayer,
    version: &DatasetVersion,
    meta: &Meta,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<Result<Option<Style>, (&'static str, String)>> {
    if matches!(meta, Meta::Table(_)) {
        return Ok(Err(("version_id", no_places())));
    }
    if !has_map(meta, layer.variable, layer.step) {
        return Ok(Err(("step", no_map())));
    }
    let knows = |name: &String| match meta {
        Meta::Vector(vector) => vector.layers.iter().any(|layer| layer.name == *name),
        Meta::Raster(_) | Meta::Table(_) => false,
    };
    if !layer.off.iter().all(knows) {
        return Ok(Err(("off", lang::get!("The file has no layer with this name."))));
    }
    let Some(style) = &layer.style else {
        return Ok(Ok(None));
    };
    // Which colours a raster takes is only in its file.
    let colouring = match meta {
        Meta::Raster(_) => Some(tiles.colouring(files.clone(), &MapFile::first(version)?).await?),
        Meta::Vector(_) | Meta::Table(_) => None,
    };

    Ok(match styles::check(style.clone(), meta, colouring) {
        Ok(style) => Ok(Some(style)),
        Err(problem) => Err(("style", problem)),
    })
}
