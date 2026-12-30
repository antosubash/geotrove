use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Dataset, Meta, Review};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Raster,
    Vector,
    /// An archive of photos, which become rows of `images`.
    Images,
    /// Rows without places. It has no map.
    Table,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The server itself fetches the original.
    Importing,
    Uploading,
    Converting,
    Ready,
    Failed,
}

/// The table also has `footprint`, a PostGIS polygon that only SQL reads and writes.
#[model]
pub struct DatasetVersion {
    pub id: Uuid,
    pub dataset_id: Uuid,
    pub number: i32,
    pub kind: Kind,
    pub status: Status,
    pub failure_reason: Option<String>,
    pub original_key: String,
    pub original_deleted_at: Option<Timestamp>,
    pub original_name: String,
    pub size_bytes: i64,
    pub convert_bytes: Option<i64>,
    /// The size of everything that was made from the original.
    pub derived_bytes: Option<i64>,
    pub upload_id: Option<String>,
    pub meta: Option<serde_json::Value>,
    /// A [`PointsFrom`], for a table that needed its owner to choose.
    pub points_from: Option<serde_json::Value>,
    /// Set while only those who may edit the dataset get the version's files.
    pub withdrawn_at: Option<Timestamp>,
    pub withdrawn_reason: Option<String>,
    /// Until this is set, only those who may edit the dataset learn that the version exists.
    pub released_at: Option<Timestamp>,
    /// An assistant uploaded it, so it is not released by itself while others can find the dataset.
    #[default]
    pub needs_release: bool,
    /// What the uploader says has changed since the version before.
    pub change_note: Option<String>,
    /// SHA-256 of the original, in lower case. Missing for versions converted before it was kept.
    pub checksum: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub dataset: BelongsTo<Dataset>,
    #[has_many(foreign_key = "version_id")]
    pub reviews: HasMany<Review>,
}

/// The columns of a CSV or Parquet file that made no points, and which two its owner chose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointsFrom {
    pub columns: Vec<String>,
    /// Longitude and latitude.
    pub chosen: Option<[String; 2]>,
}

impl DatasetVersion {
    pub fn columns_to_choose(&self) -> Option<PointsFrom> {
        serde_json::from_value(self.points_from.clone()?).ok()
    }

    /// What columns can be chosen now. A conversion that failed for want of them gets them. So does a table that is
    /// ready, whose columns may be places after all, and a map of columns that were chosen, perhaps wrongly. A ready
    /// version never changes, so those two make the next one. A withdrawn file is not to be served again that way.
    pub fn takes_columns(&self) -> Option<PointsFrom> {
        let from = self.columns_to_choose()?;
        let again = self.kind == Kind::Table || from.chosen.is_some();
        let takes = match self.status {
            Status::Failed => true,
            Status::Ready => again && self.withdrawn_at.is_none(),
            _ => false,
        };
        takes.then_some(from)
    }

    /// The version that people with access to a dataset get. It may be withdrawn, so check `withdrawal` too.
    pub async fn newest_shown(dataset_id: Uuid) -> laravel::Result<Option<Self>> {
        DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(dataset_id) & DatasetVersion::shown())
            .order_by(DatasetVersion::number.desc())
            .first()
            .await
    }

    /// The version that the addresses of a dataset give to programs. Unlike the page, they give none while the newest
    /// is withdrawn, rather than an earlier one or the withdrawn file.
    pub async fn newest_offered(dataset_id: Uuid) -> laravel::Result<Option<Self>> {
        let newest = Self::newest_shown(dataset_id).await?;

        Ok(newest.filter(|version| version.withdrawn_at.is_none()))
    }

    /// What everyone who sees the dataset learns about a withdrawn version.
    pub fn withdrawal(&self) -> Option<Value> {
        let at = self.withdrawn_at.as_ref()?;

        Some(json!({ "at": at, "reason": self.withdrawn_reason }))
    }

    /// For the API. Only for people who may see the dataset.
    pub fn described(&self) -> Value {
        // The levels of its map tiles, which a program such as QGIS has to be told. Only a ready version has them.
        let meta = Meta::of(self).ok();
        let extent = meta.as_ref().and_then(Meta::extent);

        json!({
            "min_zoom": extent.map(|extent| extent.minzoom),
            "max_zoom": extent.map(|extent| extent.maxzoom),
            "id": self.id,
            "dataset_id": self.dataset_id,
            "number": self.number,
            "kind": self.kind,
            "status": self.status,
            "name": self.original_name,
            "size_bytes": self.size_bytes,
            "released_at": self.released_at,
            "change_note": self.change_note,
            "checksum": self.checksum,
        })
    }

    /// Where the map-ready copy is stored. Built from the id, never from anything a user typed.
    pub fn derived_key(&self) -> String {
        format!("derived/{}/{}", self.id, self.derived_name())
    }

    /// Where the file of one map is stored. `name` is one that the version's facts give.
    pub fn map_key(&self, name: &str) -> String {
        format!("derived/{}/{name}", self.id)
    }

    /// Where the attribute table of layer `number` of the map is stored.
    pub fn table_key(&self, number: usize) -> String {
        format!("derived/{}/{}", self.id, table_name(number))
    }

    /// Where the shapes of layer `number` are stored, to be searched by area.
    pub fn features_key(&self, number: usize) -> String {
        format!("derived/{}/{}", self.id, features_name(number))
    }

    /// Where the list is stored that says where each row is in those shapes.
    pub fn features_rows_key(&self, number: usize) -> String {
        format!("derived/{}/{}", self.id, features_rows_name(number))
    }

    /// The converter gives its output the same name.
    pub fn derived_name(&self) -> &'static str {
        match self.kind {
            // The same file as `table_key(0)`: a table has nothing else.
            Kind::Table => "table-0.parquet",
            Kind::Raster => "raster.tif",
            Kind::Vector => "vector.pmtiles",
            // A folder. Its photos are stored one by one, and never under `derived_key`.
            Kind::Images => "photos",
        }
    }
}

/// The converter gives the table it writes the same name.
pub fn table_name(number: usize) -> String {
    format!("table-{number}.parquet")
}

/// The converter gives the files of the shapes these names.
pub fn features_name(number: usize) -> String {
    format!("features-{number}.fgb")
}

pub fn features_rows_name(number: usize) -> String {
    format!("features-{number}.rows")
}
