//! What the catalog finds. Every query starts from what the visitor may see or find, so that no list, count or
//! outline can show more than the dataset's page would.

use std::collections::{HashMap, HashSet};

use laravel::db::{self, Builder, Condition, IntoExpr};
use laravel::lang;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;

use crate::models::{Dataset, DatasetVersion, Kind};
use crate::policies::Visitor;
use crate::services::collections::OPEN_LICENCES;
use crate::services::shapes::Shape;

/// The longest text to search for.
pub const WORDS: usize = 200;
/// The longest keyword or licence to filter by, which is as long as a stored one can be.
const NAME: usize = 255;
/// More licences and keywords than these would make a page that nobody reads through. The most used stay.
const LICENCES: u64 = 100;
const KEYWORDS: u64 = 200;

/// The filters as the address has them. An empty field does not narrow.
///
/// All are text, and checked in `filters`: the framework drops a query parameter that is wrong, and a
/// wrong box must not quietly show the whole catalog.
#[laravel::query]
#[derive(Default)]
pub struct Asked {
    #[default]
    pub q: String,
    #[default]
    pub bbox: String,
    #[default]
    pub from: String,
    #[default]
    pub to: String,
    #[default]
    pub kind: String,
    #[default]
    pub keyword: String,
    #[default]
    pub licence: String,
    #[default]
    pub sort: String,
}

/// Where the outline of a dataset has to be.
#[derive(Clone)]
pub enum Area {
    /// West, south, east and north in degrees. West is above east for a box across longitude 180.
    Box([f64; 4]),
    Shape(Shape),
}

/// Nothing set narrows nothing.
#[derive(Default)]
pub struct Filters {
    words: Option<String>,
    area: Option<Area>,
    from: Option<Date>,
    to: Option<Date>,
    kind: Option<Kind>,
    keyword: Option<String>,
    licence: Option<String>,
    sort: Option<Sort>,
}

/// An order that someone chose. Without one, the best match comes first with words and the newest without.
#[derive(Clone, Copy)]
enum Sort {
    Newest,
    Oldest,
    Title,
}

impl Asked {
    /// The checked filters, or what is wrong with them.
    pub fn filters(&self) -> Result<Filters, InvalidInput> {
        let mut errors = InvalidInput::new();
        let words = some(&self.q);
        // PostgreSQL cannot take the NUL character.
        if words.is_some_and(|words| words.contains('\0') || words.chars().count() > WORDS) {
            errors.add("q", lang::get!("Search with at most 200 characters of text."));
        }
        let area = some(&self.bbox).and_then(|text| {
            let area = bounds(text);
            if area.is_none() {
                errors.add(
                    "bbox",
                    lang::get!("Enter a box as west, south, east and north in degrees."),
                );
            }
            area
        });
        let mut date = |field: &str, text: &str| {
            let text = some(text)?;
            // PostgreSQL holds no date from before 4713 BC, which the parser does accept.
            let date = text.parse::<Date>().ok().filter(|date| date.year() >= 1);
            if date.is_none() {
                errors.add(field, lang::get!("Enter a date, such as 2024-05-31."));
            }
            date
        };
        let (from, to) = (date("from", &self.from), date("to", &self.to));
        if let (Some(from), Some(to)) = (from, to)
            && to < from
        {
            errors.add("to", lang::get!("The end cannot be before the start."));
        }
        let kind = match some(&self.kind) {
            None => None,
            Some("raster") => Some(Kind::Raster),
            Some("vector") => Some(Kind::Vector),
            Some("images") => Some(Kind::Images),
            Some("table") => Some(Kind::Table),
            Some(_) => {
                errors.add("kind", lang::get!("The type is raster, vector, images or table."));
                None
            }
        };
        let mut name = |field: &str, text: &str| {
            let text = some(text)?;
            if text.contains('\0') || text.chars().count() > NAME {
                errors.add(
                    field,
                    match field {
                        "keyword" => lang::get!("The keyword has at most :count characters.", count = NAME),
                        _ => lang::get!("The licence has at most :count characters.", count = NAME),
                    },
                );
            }
            Some(text.to_owned())
        };
        let (keyword, licence) = (name("keyword", &self.keyword), name("licence", &self.licence));
        let sort = match some(&self.sort) {
            None => None,
            Some("newest") => Some(Sort::Newest),
            Some("oldest") => Some(Sort::Oldest),
            Some("title") => Some(Sort::Title),
            Some(_) => {
                errors.add("sort", lang::get!("The order is newest, oldest or title."));
                None
            }
        };

        if errors.errors().is_empty() {
            Ok(Filters {
                words: words.map(str::to_owned),
                area: area.map(Area::Box),
                from,
                to,
                kind,
                keyword,
                licence,
                sort,
            })
        } else {
            Err(errors)
        }
    }
}

fn some(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|text| !text.is_empty())
}

/// West, south, east and north, if the text is a box on the globe.
pub(super) fn bounds(text: &str) -> Option<[f64; 4]> {
    let numbers: Vec<f64> = text
        .split(',')
        .map(|number| number.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [west, south, east, north]: [f64; 4] = numbers.try_into().ok()?;

    // NaN is in no range.
    let longitudes = -180.0..=180.0;
    let latitudes = -90.0..=90.0;
    (longitudes.contains(&west)
        && longitudes.contains(&east)
        && latitudes.contains(&south)
        && latitudes.contains(&north)
        && south <= north)
        .then_some([west, south, east, north])
}

impl Filters {
    /// Only words, for a search box that has nothing else. What the database cannot take is left out, and the rest cut off.
    pub(super) fn searching(text: &str) -> Self {
        Self {
            words: some(text).map(|words| words.chars().filter(|c| *c != '\0').take(WORDS).collect()),
            ..Self::default()
        }
    }

    /// Only an area, for a list that has its own other filters.
    pub(super) fn within(area: Option<Area>) -> Self {
        Self {
            area,
            ..Self::default()
        }
    }
}

/// The datasets that match and that the visitor may open, in the order asked for.
pub fn matching(visitor: &Visitor, filters: &Filters) -> Builder<Dataset> {
    narrowed(Dataset::visible_to(visitor), visitor, filters)
}

/// The same with those that the visitor can only find. For the list of the catalog, and for nothing else.
///
/// A search by area leaves those out: whoever finds a dataset must not learn where it lies, box by box.
pub fn findable(visitor: &Visitor, filters: &Filters) -> Builder<Dataset> {
    if filters.area.is_some() {
        return matching(visitor, filters);
    }

    narrowed(Dataset::found_by(visitor), visitor, filters)
}

fn narrowed(among: Condition, visitor: &Visitor, filters: &Filters) -> Builder<Dataset> {
    let search = filters.words.as_deref().map(|words| {
        db::search(["title", "description", "keywords"], words)
            .language("simple")
            .websearch()
    });

    let mut query = Dataset::query().filter(among);
    if let Some(search) = search {
        query = query.filter(search.clone());
        if filters.sort.is_none() {
            query = query.order_by(search.relevance().desc());
        }
    }
    if let Some(licence) = &filters.licence {
        query = query.filter(Dataset::licence.is_in(spellings(licence)));
    }
    if let Some(keyword) = &filters.keyword {
        query = query.filter(has_keyword(keyword));
    }
    if filters.from.is_some() || filters.to.is_some() {
        query = query.filter(overlapping(filters.from, filters.to));
    }
    let shown = match (filters.kind.map(of_kind), filters.area.as_ref().map(touching)) {
        (Some(kind), Some(area)) => Some(kind & area),
        (kind, area) => kind.or(area),
    };
    if let Some(shown) = shown {
        query = query.filter(shown_where(visitor, shown));
    }

    query = match filters.sort {
        Some(Sort::Oldest) => query.order_by(Dataset::created_at.asc()),
        Some(Sort::Title) => {
            let title = Dataset::title.into_expr();
            query.order_by(db::raw!("lower({title})"))
        }
        Some(Sort::Newest) | None => query.order_by(Dataset::created_at.desc()),
    };
    // The id keeps the order, and with it the pages, the same between requests.
    query.order_by(Dataset::id.asc())
}

/// Collections of photos write a CC licence with hyphens, datasets with spaces. Either finds both.
fn spellings(licence: &str) -> Vec<String> {
    let spaced = |hyphens: &str| {
        let text = hyphens.replacen('-', " ", 1);
        match text.rsplit_once('-') {
            Some((name, version)) if version.starts_with(|first: char| first.is_ascii_digit()) => {
                format!("{name} {version}")
            }
            _ => text,
        }
    };
    OPEN_LICENCES
        .iter()
        .map(|hyphens| [(*hyphens).to_owned(), spaced(hyphens)])
        .find(|both| both.iter().any(|one| one == licence))
        .map_or_else(|| vec![licence.to_owned()], Vec::from)
}

/// Datasets with this keyword among their lines, however it is capitalised.
fn has_keyword(keyword: &str) -> Condition {
    let keywords = Dataset::keywords.into_expr();
    db::raw!("lower({keyword}) = ANY(string_to_array(lower({keywords}), chr(10)))").into()
}

/// The licences and keywords to filter by.
pub struct Choices {
    pub licences: Vec<String>,
    /// Each once, however it is capitalised.
    pub keywords: Vec<String>,
}

#[derive(db::FromRow)]
struct Choice {
    name: String,
}

/// What the datasets that the visitor can find have. Anything from others would tell that they exist.
pub async fn choices(visitor: &Visitor) -> laravel::Result<Choices> {
    let found = || Dataset::query().filter(Dataset::found_by(visitor));

    let licences = db::table(db::sub(found(), "found"))
        .select([db::raw!("licence").alias("name")])
        .group_by(["licence"])
        .order_by(db::raw!("count(*)").desc())
        .order_by("licence")
        .limit(LICENCES)
        .get::<Choice>()
        .await?;
    let words = db::table(db::sub(found(), "found"))
        .select([db::raw!("unnest(string_to_array(keywords, chr(10)))").alias("keyword")]);
    let keywords = db::table(db::sub(words, "words"))
        .select([db::raw!("min(keyword)").alias("name")])
        .filter(db::raw!("keyword <> ''"))
        .group_by([db::raw!("lower(keyword)")])
        .order_by(db::raw!("count(*)").desc())
        .order_by(db::raw!("lower(keyword)"))
        .limit(KEYWORDS)
        .get::<Choice>()
        .await?;

    // Shown by name, whichever are the most used.
    let by_name = |choices: Vec<Choice>| {
        let mut names: Vec<_> = choices.into_iter().map(|choice| choice.name).collect();
        names.sort_by_cached_key(|name| name.to_lowercase());
        names
    };
    Ok(Choices {
        licences: by_name(licences),
        keywords: by_name(keywords),
    })
}

/// Datasets with a time that shares at least a day with the one asked for.
fn overlapping(from: Option<Date>, to: Option<Date>) -> Condition {
    let mut condition = Dataset::covers_from.is_not_null() | Dataset::covers_to.is_not_null();
    if let Some(to) = to {
        condition &= Dataset::covers_from.is_null() | Dataset::covers_from.le(to);
    }
    if let Some(from) = from {
        condition &= Dataset::covers_to.is_null() | Dataset::covers_to.ge(from);
    }
    condition
}

/// Datasets whose newest shown version fits. The kind and the outline come from it and no other, or they
/// could give away a version that is not shown. A withdrawn one gives them only to those who may edit.
fn shown_where(visitor: &Visitor, condition: Condition) -> Condition {
    let present: Condition = db::raw!("withdrawn_at IS NULL").into();
    newest_where(condition.clone() & present) | (Dataset::edited_by(visitor) & newest_where(condition))
}

/// The condition is about the newest version, so that an older one never takes its place.
pub(super) fn newest_where(condition: Condition) -> Condition {
    let dataset = Dataset::id.into_expr();
    let shown = DatasetVersion::shown().into_expr();
    // Read once for the whole query: a subquery for each dataset made large catalogs slow.
    db::raw!(
        "{dataset} IN (
            SELECT dataset_id FROM (
                SELECT DISTINCT ON (dataset_id) dataset_id, kind, footprint, withdrawn_at, released_at FROM dataset_versions
                WHERE {shown} ORDER BY dataset_id, number DESC
            ) AS newest WHERE {condition})"
    )
    .into()
}

fn of_kind(kind: Kind) -> Condition {
    let kind = match kind {
        Kind::Raster => "raster",
        Kind::Vector => "vector",
        Kind::Images => "images",
        Kind::Table => "table",
    };
    db::raw!("kind = {kind}").into()
}

fn touching(area: &Area) -> Condition {
    let [west, south, east, north] = match area {
        Area::Box(edges) => *edges,
        Area::Shape(shape) => {
            let shape = shape.as_geojson().to_owned();
            // The outline of a single place is a polygon without area, which nothing touches. Its envelope is the
            // point itself. The shape is in brackets of its own, so that it is read once and not for every dataset.
            return db::raw!(
                "ST_Intersects(ST_Envelope(footprint), (SELECT ST_SetSRID(ST_GeomFromGeoJSON({shape}), 4326)))"
            )
            .into();
        }
    };
    // A box across longitude 180 is one part on each side of it.
    let (first_east, second_west) = if west <= east { (east, west) } else { (180.0, -180.0) };
    db::raw!(
        "(ST_Intersects(footprint, ST_MakeEnvelope({west}, {south}, {first_east}, {north}, 4326))
          OR ST_Intersects(footprint, ST_MakeEnvelope({second_west}, {south}, {east}, {north}, 4326)))"
    )
    .into()
}

/// Datasets whose shown version has an outline.
pub fn outlined(visitor: &Visitor) -> Condition {
    shown_where(visitor, db::raw!("footprint IS NOT NULL").into())
}

#[derive(db::FromRow)]
struct Row {
    dataset_id: Uuid,
    version: Uuid,
    kind: String,
    withdrawn: bool,
    west: Option<f64>,
    south: Option<f64>,
    east: Option<f64>,
    north: Option<f64>,
}

/// The version of a dataset that the catalog shows.
pub struct Shown {
    pub version: Uuid,
    pub kind: String,
    pub withdrawn: bool,
    /// West, south, east and north.
    pub bounds: Option<[f64; 4]>,
}

/// The shown versions of datasets that the caller has found with `matching` or `findable`. Give the version and
/// its bounds only for those that the visitor may open.
pub async fn shown(visitor: &Visitor, ids: &[Uuid]) -> laravel::Result<HashMap<Uuid, Shown>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }

    // Not through the model, which does not have the footprint.
    let rows = db::table("dataset_versions")
        .select(["dataset_id"])
        .add_select([
            db::raw!("id").alias("version"),
            db::raw!("kind::text").alias("kind"),
            db::raw!("withdrawn_at IS NOT NULL").alias("withdrawn"),
            db::raw!("ST_XMin(footprint)").alias("west"),
            db::raw!("ST_YMin(footprint)").alias("south"),
            db::raw!("ST_XMax(footprint)").alias("east"),
            db::raw!("ST_YMax(footprint)").alias("north"),
        ])
        .filter(DatasetVersion::dataset_id.is_in(ids.to_vec()) & DatasetVersion::shown())
        .order_by("number")
        .get::<Row>()
        .await?;

    // The newest of each dataset comes last, and so stays.
    let mut newest: HashMap<_, _> = rows.into_iter().map(|row| (row.dataset_id, row)).collect();
    let withdrawn: Vec<_> = newest
        .values()
        .filter(|row| row.withdrawn)
        .map(|row| row.dataset_id)
        .collect();
    if !withdrawn.is_empty() {
        let editable: HashSet<_> = Dataset::query()
            .filter(Dataset::id.is_in(withdrawn) & Dataset::edited_by(visitor))
            .get()
            .await?
            .into_iter()
            .map(|dataset| dataset.id)
            .collect();
        newest.retain(|id, row| !row.withdrawn || editable.contains(id));
    }

    Ok(newest
        .into_iter()
        .map(|(id, row)| {
            let bounds = match (row.west, row.south, row.east, row.north) {
                (Some(west), Some(south), Some(east), Some(north)) => Some([west, south, east, north]),
                _ => None,
            };
            let shown = Shown {
                version: row.version,
                kind: row.kind,
                withdrawn: row.withdrawn,
                bounds,
            };
            (id, shown)
        })
        .collect())
}
