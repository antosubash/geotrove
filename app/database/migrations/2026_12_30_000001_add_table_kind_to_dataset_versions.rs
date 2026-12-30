use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("dataset_versions", |table| {
            table.enumeration("kind", ["raster", "vector", "images", "table"]).change();
        })
        .await?;

    Ok(())
}
