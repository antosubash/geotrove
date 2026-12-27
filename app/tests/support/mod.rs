use app::models::{Dataset, DatasetVersion, Grant, Kind, Status, User};
use laravel::model::create;
use laravel::prelude::Dates;
use laravel::time::{Timestamp, ToSpan};

pub fn in_days(days: i64) -> Option<Timestamp> {
    Some(laravel::now().plus(days.days()).into())
}

/// Everyone who may ask for a dataset, and who of them may see and manage it.
pub struct People {
    pub dataset: Dataset,
    pub owner: User,
    pub colleague: User,
    pub refused: Vec<(&'static str, Option<User>)>,
}

pub async fn people() -> laravel::Result<People> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let (colleague, expired) = (user().await?, user().await?);
    let unverified = User::factory().unverified().create().await?;
    grant(&dataset, &colleague, None).await?;
    grant(&dataset, &expired, in_days(-1)).await?;
    grant(&dataset, &unverified, None).await?;

    // Someone else's dataset, shared with someone else, which must not turn up anywhere.
    grant(&dataset_of(&user().await?).await?, &user().await?, None).await?;

    Ok(People {
        dataset,
        owner,
        colleague,
        refused: vec![
            ("guest", None),
            ("stranger", Some(user().await?)),
            ("unverified account", Some(unverified)),
            ("colleague with an expired grant", Some(expired)),
        ],
    })
}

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
