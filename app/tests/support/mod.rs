use app::models::{Dataset, Grant, User};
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
