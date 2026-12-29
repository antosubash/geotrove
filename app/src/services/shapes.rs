//! The shapes that a stranger may search by. A shape decides how much work a search takes, so it has at most
//! `MAX_POSITIONS` positions, it has to be valid, and the search by it stops after a time.

use std::time::Duration;

use laravel::container::singleton;
use laravel::db::{self, DatabaseError};
use laravel::task;
use serde_json::{Value, json};

use crate::services::places::{Person, Place, Places};

/// Far more than anyone draws by hand. With 10,000 datasets, each query of a guest's search by the slowest shapes tried
/// takes under two seconds on a quiet server.
pub const MAX_POSITIONS: usize = 1000;

/// A search by a shape keeps a processor and a database connection busy, so only so many run at once.
const AT_ONCE: usize = 4;
const GUESTS_AT_ONCE: usize = 3;
/// How many of those one person may have, with all their tokens together.
const EACH_AT_ONCE: usize = 2;

pub struct Searches {
    places: Places,
}

#[singleton]
async fn searches() -> laravel::Result<Searches> {
    Ok(Searches {
        places: Places::new(AT_ONCE, GUESTS_AT_ONCE, EACH_AT_ONCE),
    })
}

impl Searches {
    /// A place to search in, or `None` if none came free within `wait`. It is taken before a connection is.
    pub async fn place(&self, person: &Person, wait: Duration) -> laravel::Result<Option<Place>> {
        self.places.take(Some(person), wait).await
    }
}

/// A GeoJSON geometry that was checked, without heights and members of its own.
#[derive(Clone, Debug)]
pub struct Shape(String);

impl Shape {
    pub fn as_geojson(&self) -> &str {
        &self.0
    }

    /// The shape of a GeoJSON geometry, or `None` if it is none or too large. Whether its lines cross is
    /// for `is_valid`.
    pub fn read(sent: &Value) -> Option<Self> {
        let mut left = MAX_POSITIONS;
        let shape = geometry(sent, &mut left, true)?;

        Some(Self(shape.to_string()))
    }

    /// Whether the database can search by it: a polygon that crosses itself has no inside.
    pub async fn is_valid(&self) -> laravel::Result<bool> {
        let shape = self.as_geojson();
        let valid = db::query!("SELECT ST_IsValid(ST_GeomFromGeoJSON({shape}))")
            .scalar::<bool>()
            .await?;

        Ok(valid == Some(true))
    }
}

fn geometry(sent: &Value, left: &mut usize, may_collect: bool) -> Option<Value> {
    let kind = sent.get("type")?.as_str()?;
    if kind == "GeometryCollection" {
        // One level, as GeoJSON advises, so that reading cannot go deep.
        let geometries = sent.get("geometries")?.as_array().filter(|_| may_collect)?;
        let geometries = list(geometries, 1, |one| geometry(one, left, false))?;

        return Some(json!({ "type": kind, "geometries": geometries }));
    }

    let sent = sent.get("coordinates")?;
    let coordinates = match kind {
        "Point" => position(sent, left)?,
        "MultiPoint" => positions(sent, 1, left)?,
        "LineString" => positions(sent, 2, left)?,
        "MultiLineString" => list(sent.as_array()?, 1, |line| positions(line, 2, left))?,
        "Polygon" => rings(sent, left)?,
        "MultiPolygon" => list(sent.as_array()?, 1, |polygon| rings(polygon, left))?,
        _ => return None,
    };

    Some(json!({ "type": kind, "coordinates": coordinates }))
}

fn list(sent: &[Value], fewest: usize, one: impl FnMut(&Value) -> Option<Value>) -> Option<Value> {
    if sent.len() < fewest {
        return None;
    }
    let all: Option<Vec<Value>> = sent.iter().map(one).collect();

    Some(all?.into())
}

/// Longitude and latitude. A height is left out.
fn position(sent: &Value, left: &mut usize) -> Option<Value> {
    *left = left.checked_sub(1)?;
    let (longitude, latitude) = match sent.as_array()?.as_slice() {
        [longitude, latitude] | [longitude, latitude, _] => (longitude.as_f64()?, latitude.as_f64()?),
        _ => return None,
    };

    ((-180.0..=180.0).contains(&longitude) && (-90.0..=90.0).contains(&latitude)).then(|| json!([longitude, latitude]))
}

fn positions(sent: &Value, fewest: usize, left: &mut usize) -> Option<Value> {
    list(sent.as_array()?, fewest, |one| position(one, left))
}

/// Each ring of a polygon ends where it starts.
fn rings(sent: &Value, left: &mut usize) -> Option<Value> {
    list(sent.as_array()?, 1, |ring| {
        let ring = positions(ring, 4, left)?;
        let closed = ring.as_array()?.first() == ring.as_array()?.last();

        closed.then_some(ring)
    })
}

/// Runs a search in a task of its own, which keeps the place until the search has ended. A caller who hangs up would
/// otherwise give the place back while the database still works for them.
pub async fn holding<T: Send + 'static>(
    place: Place,
    search: impl Future<Output = laravel::Result<T>> + Send + 'static,
) -> laravel::Result<T> {
    task::spawn(async move {
        let _place = place;
        search.await
    })
    .await?
}

/// What `search` answers, or `None` if the database stopped one of its queries after `limit`.
pub async fn within<T>(
    limit: Duration,
    search: impl AsyncFnOnce() -> laravel::Result<T>,
) -> laravel::Result<Option<T>> {
    let milliseconds = limit.as_millis().to_string();
    let answer = db::transaction(async |_| {
        // Only until the transaction ends.
        db::query!("SELECT set_config('statement_timeout', {milliseconds}, true)")
            .scalar::<String>()
            .await?;
        search().await
    })
    .await;

    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(error) if stopped(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// PostgreSQL's code for a query that it cancelled.
fn stopped(error: &laravel::Error) -> bool {
    matches!(
        error.downcast_ref::<DatabaseError>(),
        Some(DatabaseError::Database(server)) if server.code.as_deref() == Some("57014")
    )
}
