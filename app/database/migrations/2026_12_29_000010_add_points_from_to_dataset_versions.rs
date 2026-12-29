use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("dataset_versions", |table| {
            // The columns of a table that made no points, and the two that its owner chose.
            table.jsonb("points_from").nullable();
        })
        .await
}
