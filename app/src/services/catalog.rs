//! What the catalog finds. Every query starts from what the visitor may see, so that no list, count or
//! outline can show more than the dataset's page would.

use std::collections::HashMap;

use laravel::db::{self, Builder, Condition, IntoExpr};
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;

use crate::models::{Dataset, DatasetVersion, Kind};
use crate::policies::Visitor;

/// The longest text to search for.
const WORDS: usize = 200;

/// The filters as the address has them. An empty field does not narrow.
///
/// All are text, and checked in `filters`: the framework drops a query parameter that is wrong, and a
/// wrong box must not quietly show the whole catalog.
#[laravel::query]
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
}

pub struct Filters {
    words: Option<String>,
    /// West, south, east and north in degrees. West is above east for a box across longitude 180.
    area: Option<[f64; 4]>,
    from: Option<Date>,
    to: Option<Date>,
    kind: Option<Kind>,
}

impl Asked {
    /// The checked filters, or what is wrong with them.
    pub fn filters(&self) -> Result<Filters, InvalidInput> {
        let mut errors = InvalidInput::new();
        let words = some(&self.q);
        // PostgreSQL cannot take the NUL character.
        if words.is_some_and(|words| words.contains('\0') || words.chars().count() > WORDS) {
            errors.add("q", "Search with at most 200 characters of text.");
        }
        let area = some(&self.bbox).and_then(|text| {
            let area = bounds(text);
            if area.is_none() {
                errors.add("bbox", "Enter a box as west, south, east and north in degrees.");
            }
            area
        });
        let mut date = |field: &str, text: &str| {
            let text = some(text)?;
            // PostgreSQL holds no date from before 4713 BC, which the parser does accept.
            let date = text.parse::<Date>().ok().filter(|date| date.year() >= 1);
            if date.is_none() {
                errors.add(field, "Enter a date, such as 2024-05-31.");
            }
            date
        };
        let (from, to) = (date("from", &self.from), date("to", &self.to));
        if let (Some(from), Some(to)) = (from, to)
            && to < from
        {
            errors.add("to", "The end cannot be before the start.");
        }
        let kind = match some(&self.kind) {
            None => None,
            Some("raster") => Some(Kind::Raster),
            Some("vector") => Some(Kind::Vector),
            Some(_) => {
                errors.add("kind", "The type is raster or vector.");
                None
            }
        };

        if errors.errors().is_empty() {
            Ok(Filters {
                words: words.map(str::to_owned),
                area,
                from,
                to,
                kind,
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
fn bounds(text: &str) -> Option<[f64; 4]> {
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

/// The datasets that match, best first with words and newest first without.
pub fn matching(visitor: &Visitor, filters: &Filters) -> Builder<Dataset> {
    let search = filters.words.as_deref().map(|words| {
        db::search(["title", "description", "keywords"], words)
            .language("simple")
            .websearch()
    });

    let mut query = Dataset::query().filter(Dataset::visible_to(visitor));
    if let Some(search) = search {
        query = query.filter(search.clone()).order_by(search.relevance().desc());
    }
    if filters.from.is_some() || filters.to.is_some() {
        query = query.filter(overlapping(filters.from, filters.to));
    }
    let shown = match (filters.kind.map(of_kind), filters.area.map(touching)) {
        (Some(kind), Some(area)) => Some(kind & area),
        (kind, area) => kind.or(area),
    };
    if let Some(shown) = shown {
        query = query.filter(shown_where(shown));
    }

    // The id keeps the order, and with it the pages, the same between requests.
    query.order_by(Dataset::created_at.desc()).order_by(Dataset::id.asc())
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
/// could give away a version that is not shown.
fn shown_where(condition: Condition) -> Condition {
    let dataset = Dataset::id.into_expr();
    let shown = DatasetVersion::shown().into_expr();
    // Read once for the whole query: a subquery for each dataset made large catalogs slow.
    db::raw!(
        "{dataset} IN (
            SELECT dataset_id FROM (
                SELECT DISTINCT ON (dataset_id) dataset_id, kind, footprint FROM dataset_versions
                WHERE {shown} ORDER BY dataset_id, number DESC
            ) AS newest WHERE {condition})"
    )
    .into()
}

fn of_kind(kind: Kind) -> Condition {
    let kind = match kind {
        Kind::Raster => "raster",
        Kind::Vector => "vector",
    };
    db::raw!("kind = {kind}").into()
}

fn touching([west, south, east, north]: [f64; 4]) -> Condition {
    // A box across longitude 180 is one part on each side of it.
    let (first_east, second_west) = if west <= east { (east, west) } else { (180.0, -180.0) };
    db::raw!(
        "(ST_Intersects(footprint, ST_MakeEnvelope({west}, {south}, {first_east}, {north}, 4326))
          OR ST_Intersects(footprint, ST_MakeEnvelope({second_west}, {south}, {east}, {north}, 4326)))"
    )
    .into()
}

/// Datasets whose shown version has an outline.
pub fn outlined() -> Condition {
    shown_where(db::raw!("footprint IS NOT NULL").into())
}

#[derive(db::FromRow)]
struct Row {
    dataset_id: Uuid,
    kind: String,
    west: Option<f64>,
    south: Option<f64>,
    east: Option<f64>,
    north: Option<f64>,
}

/// The version of a dataset that the catalog shows.
pub struct Shown {
    pub kind: String,
    /// West, south, east and north.
    pub bounds: Option<[f64; 4]>,
}

/// The shown versions of datasets that the caller has found with `matching`.
pub async fn shown(ids: &[Uuid]) -> laravel::Result<HashMap<Uuid, Shown>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }

    // Not through the model, which does not have the footprint.
    let rows = db::table("dataset_versions")
        .select(["dataset_id"])
        .add_select([
            db::raw!("kind::text").alias("kind"),
            db::raw!("ST_XMin(footprint)").alias("west"),
            db::raw!("ST_YMin(footprint)").alias("south"),
            db::raw!("ST_XMax(footprint)").alias("east"),
            db::raw!("ST_YMax(footprint)").alias("north"),
        ])
        .filter(DatasetVersion::dataset_id.is_in(ids.to_vec()) & DatasetVersion::shown())
        // The newest of each dataset comes last, and so stays.
        .order_by("number")
        .get::<Row>()
        .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let bounds = match (row.west, row.south, row.east, row.north) {
                (Some(west), Some(south), Some(east), Some(north)) => Some([west, south, east, north]),
                _ => None,
            };
            (row.dataset_id, Shown { kind: row.kind, bounds })
        })
        .collect())
}
