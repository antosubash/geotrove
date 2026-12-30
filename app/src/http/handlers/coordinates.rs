//! The columns of longitude and latitude of a CSV or Parquet file, chosen by who may upload its correction.

use laravel::auth::Auth;
use laravel::db;
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::models::{Dataset, DatasetVersion, Kind, PointsFrom, Status, User};
use crate::policies::Visitor;
use crate::services::fair_queue::{self, Work};
use crate::services::{imports, storage_use};
use crate::validation::Storable;

#[laravel::input]
#[validate(anyone)]
pub struct Columns {
    #[validate(required, max_length(200), Storable, label = "longitude column")]
    longitude_column: String,
    #[validate(required, max_length(200), Storable, label = "latitude column")]
    latitude_column: String,
}

/// Converts a file again, with these columns. A failed version is converted once more. A table that is ready, and a
/// map of columns chosen before, never change, so the new map is the next version, made from the same file.
pub async fn store(auth: Auth<User>, Params(id): Params<Uuid>, request: Request) -> laravel::Result<Redirect> {
    // Check access before the form, or a wrong form would answer something other than 404.
    let version = DatasetVersion::editable_or_404(&auth, id).await?;
    let Columns {
        longitude_column: longitude,
        latitude_column: latitude,
    } = request.validate::<Columns>().await?;
    let visitor = Visitor::of(&auth).await?;

    db::transaction(async |_| {
        let dataset = Dataset::locked_or_404(version.dataset_id, Dataset::edited_by(&visitor)).await?;
        // Locked, because the clean-up of failed conversions writes to it too.
        let mut version = DatasetVersion::query()
            .filter(DatasetVersion::id.eq(version.id))
            .lock_for_update()
            .first()
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        // A newer file takes the place of this one.
        let newest = DatasetVersion::query()
            .filter(DatasetVersion::dataset_id.eq(version.dataset_id))
            .order_by(DatasetVersion::number.desc())
            .first()
            .await?;
        let newest = newest.filter(|newest| newest.id == version.id);
        let (Some(from), Some(newest)) = (version.takes_columns(), newest) else {
            return Err(laravel::abort_with(
                409,
                lang::get!("This file is not waiting for its columns."),
            ));
        };
        let PointsFrom {
            columns,
            chosen: before,
        } = from;
        // A ready version never changes, so its map with other columns is the next one.
        let is_ready = version.status == Status::Ready;
        if !(columns.contains(&longitude) && columns.contains(&latitude)) {
            invalid!(longitude_column => lang::get!("Choose columns of this file."));
        }
        if longitude == latitude {
            invalid!(latitude_column => lang::get!("Choose two different columns."));
        }

        let chosen = [longitude.clone(), latitude.clone()];
        if is_ready && before.as_ref() == Some(&chosen) {
            invalid!(longitude_column => lang::get!("These columns already make the map."));
        }
        let chosen = Some(chosen);
        let points_from = serde_json::to_value(PointsFrom { columns, chosen })?;
        let id = if is_ready {
            // Its file is kept once, but each version has a map of its own, about as large as the one before.
            let needed = version.derived_bytes.unwrap_or(0).unsigned_abs();
            storage_use::make_room(dataset.owner_id, visitor.account(), needed, "longitude_column").await?;
            let next = create!(DatasetVersion {
                dataset_id: version.dataset_id,
                number: newest.number + 1,
                kind: Kind::Vector,
                status: Status::Converting,
                original_key: version.original_key,
                original_name: version.original_name,
                size_bytes: version.size_bytes,
                checksum: version.checksum,
                points_from: points_from,
                // Who has to release the file does not change with what is made from it.
                needs_release: version.needs_release,
            })
            .await?;
            imports::keep_attachments(version.id, next.id).await?;
            next.id
        } else {
            update!(version {
                status: Status::Converting,
                failure_reason: None,
                derived_bytes: None,
                points_from: points_from,
            })
            .await?;
            version.id
        };
        fair_queue::send_after_commit(Work::Convert, id).await
    })
    .await?;

    Ok(Redirect::back())
}
