use laravel::model::{model, row};
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// A dataset that a person marked, to find it again. It gives no access: every place that shows favourites asks who
/// may see them at that moment.
#[model]
pub struct Favourite {
    pub id: u64,
    pub user_id: u64,
    pub dataset_id: Uuid,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Favourite {
    /// One statement, so that marking twice at once does not fail.
    pub async fn mark(user_id: u64, dataset_id: Uuid) -> laravel::Result<()> {
        Favourite::upsert(
            [row!(Favourite {
                user_id: user_id,
                dataset_id: dataset_id,
            })],
            (Favourite::user_id, Favourite::dataset_id),
            (Favourite::dataset_id,),
        )
        .await?;

        Ok(())
    }

    pub async fn unmark(user_id: u64, dataset_id: Uuid) -> laravel::Result<()> {
        Favourite::query()
            .filter(Favourite::user_id.eq(user_id) & Favourite::dataset_id.eq(dataset_id))
            .delete()
            .await?;

        Ok(())
    }

    pub async fn is_marked(user_id: u64, dataset_id: Uuid) -> laravel::Result<bool> {
        Favourite::query()
            .filter(Favourite::user_id.eq(user_id) & Favourite::dataset_id.eq(dataset_id))
            .exists()
            .await
    }

    /// Also those that the person may no longer see.
    pub async fn datasets_of(user_id: u64) -> laravel::Result<Vec<Uuid>> {
        let marks = Favourite::query().filter(Favourite::user_id.eq(user_id)).get().await?;

        Ok(marks.into_iter().map(|mark| mark.dataset_id).collect())
    }
}
