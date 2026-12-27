use app::models::{Dataset, DatasetVersion, Grant, Kind, Status, User};
use laravel::model::create;
use laravel::time::Timestamp;

/// A person with a confirmed email address.
pub async fn user() -> laravel::Result<User> {
    User::factory().create().await
}

pub async fn dataset_of(owner: &User) -> laravel::Result<Dataset> {
    create!(Dataset {
        owner_id: owner.id,
        title: "Snow depth",
        description: "Measured every winter.",
        licence: "CC BY 4.0",
    })
    .await
}

pub async fn grant(dataset: &Dataset, user: &User, expires_at: Option<Timestamp>) -> laravel::Result<Grant> {
    create!(Grant {
        dataset_id: dataset.id,
        user_id: user.id,
        expires_at: expires_at,
    })
    .await
}

pub async fn version_of(dataset: &Dataset) -> laravel::Result<DatasetVersion> {
    create!(DatasetVersion {
        dataset_id: dataset.id,
        number: 1,
        kind: Kind::Raster,
        status: Status::Ready,
        original_key: "originals/test",
        original_name: "snow.tif",
        size_bytes: 1,
    })
    .await
}
